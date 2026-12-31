//! Motor del layout. Se recorre por niveles (BFS) para que `max_rects` corte siempre un nivel
//! completo (sin huecos) y al final se reordena a preorden con una pila explícita.
//! Nada recursivo: la profundidad solo cuesta memoria de `Vec`.

use crate::{Kind, Params, Rect, TreeView};

/// Hijo con tamaño > 0. `pos` conserva el orden original para desempatar (orden estable).
#[derive(Clone, Copy)]
struct Item {
    size: u64,
    pos: u32,
    id: u32,
}

/// Carpeta abierta pendiente de expandir: índice de su rect y su interior.
struct Job {
    idx: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Ctx<'a, V: ?Sized> {
    view: &'a V,
    p: &'a Params,
    pad: f64,
    gap: f64,
    header_h: f64,
    out: Vec<Rect>,
    /// Rango de hijos (en `out`) de cada rect; (0, 0) si no tiene.
    kids: Vec<(u32, u32)>,
    jobs: Vec<Job>,
    scratch: Vec<Item>,
    cells: Vec<[f64; 4]>,
}

#[inline]
fn r32(v: f64) -> f64 {
    v as f32 as f64
}

pub(crate) fn run<V: TreeView + ?Sized>(view: &V, root: u32, p: &Params) -> Vec<Rect> {
    let (w, h) = (p.width as f64, p.height as f64);
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Vec::new();
    }
    let mut c = Ctx {
        view,
        p,
        pad: (p.pad as f64).max(0.0),
        gap: (p.gap as f64).max(0.0),
        header_h: (p.header_h as f64).max(0.0),
        out: Vec::with_capacity(4096),
        kids: Vec::with_capacity(4096),
        jobs: Vec::new(),
        scratch: Vec::new(),
        cells: Vec::new(),
    };
    // Hijos de la raíz: toda el área, sin marco.
    c.expand(root, 1, 0.0, 0.0, w, h);
    let root_end = c.out.len() as u32;

    let mut qi = 0;
    while qi < c.jobs.len() {
        let (idx, x, y, w, h) = {
            let j = &c.jobs[qi];
            (j.idx as usize, j.x, j.y, j.w, j.h)
        };
        qi += 1;
        if c.out.len() >= c.p.max_rects {
            // Tope alcanzado: ya no se abren más carpetas.
            c.out[idx].kind = Kind::DirLeaf;
            c.out[idx].header = false;
            continue;
        }
        let start = c.out.len() as u32;
        let depth = c.out[idx].depth + 1;
        let id = c.out[idx].id;
        c.expand(id, depth, x, y, w, h);
        c.kids[idx] = (start, c.out.len() as u32);
    }

    // Paso a preorden.
    let mut res = Vec::with_capacity(c.out.len());
    let mut stack: Vec<(u32, u32)> = vec![(0, root_end)];
    while let Some((cur, end)) = stack.pop() {
        if cur >= end {
            continue;
        }
        res.push(c.out[cur as usize]);
        if cur + 1 < end {
            stack.push((cur + 1, end));
        }
        let (ks, ke) = c.kids[cur as usize];
        if ke > ks {
            stack.push((ks, ke));
        }
    }
    res
}

impl<V: TreeView + ?Sized> Ctx<'_, V> {
    /// Reparte el interior (x, y, w, h) entre los hijos de `folder` y emite sus rects.
    fn expand(&mut self, folder: u32, depth: u16, x: f64, y: f64, w: f64, h: f64) {
        if !(w > 0.0 && h > 0.0) {
            return;
        }
        let view = self.view;
        let children = view.children(folder);
        self.scratch.clear();
        let min_a = self.p.min_item_area as f64;
        let dsz = view.size(folder);
        let mut total = 0u64;
        let mut small_n = 0u32;
        let mut small_sz = 0u64;
        let mut small_item = Item { size: 0, pos: 0, id: 0 };
        if dsz > 0 {
            // Una sola pasada: el umbral de "pequeño" sale del tamaño de la carpeta; solo los
            // grandes entran en `scratch` y los pequeños se cuentan y suman.
            let k = w * h / dsz as f64;
            for (pos, &c) in children.iter().enumerate() {
                let s = view.size(c);
                if s == 0 {
                    continue;
                }
                total = total.saturating_add(s);
                let it = Item { size: s, pos: pos as u32, id: c };
                if (s as f64) * k < min_a {
                    small_n += 1;
                    small_sz += s;
                    small_item = it;
                } else {
                    self.scratch.push(it);
                }
            }
        } else {
            // Vista incoherente (carpeta a 0 con hijos > 0): se suma a mano.
            for (pos, &c) in children.iter().enumerate() {
                let s = view.size(c);
                if s > 0 {
                    total = total.saturating_add(s);
                    self.scratch.push(Item { size: s, pos: pos as u32, id: c });
                }
            }
            let k = w * h / total.max(1) as f64;
            let mut nb = 0usize;
            for i in 0..self.scratch.len() {
                let it = self.scratch[i];
                if (it.size as f64) * k < min_a {
                    small_n += 1;
                    small_sz += it.size;
                    small_item = it;
                } else {
                    self.scratch[nb] = it;
                    nb += 1;
                }
            }
            self.scratch.truncate(nb);
        }
        if total == 0 {
            return;
        }
        // Área (px²) por unidad de tamaño real de los hijos (el tiling usa su suma exacta).
        let k = w * h / total as f64;
        if self.scratch.len() > 1 {
            self.scratch
                .sort_unstable_by(|a, b| b.size.cmp(&a.size).then(a.pos.cmp(&b.pos)));
        }
        let mut has_rest = false;
        if small_n >= 2 {
            has_rest = true;
            self.scratch.push(Item { size: small_sz, pos: u32::MAX, id: folder });
        } else if small_n == 1 {
            self.scratch.push(small_item);
        }

        squarify(&self.scratch, total, x, y, w, h, &mut self.cells);

        let n = self.scratch.len();
        for i in 0..n {
            let it = self.scratch[i];
            let [cx, cy, mut cw, mut ch] = self.cells[i];
            if !(cw > 0.0 && ch > 0.0) {
                continue;
            }
            let is_rest = has_rest && i == n - 1;
            if is_rest && (it.size as f64) * k < 4.0 {
                continue;
            }
            if cw - self.gap >= 1.0 {
                cw -= self.gap;
            }
            if ch - self.gap >= 1.0 {
                ch -= self.gap;
            }
            let (rx, ry, rw, rh) = (r32(cx), r32(cy), r32(cw), r32(ch));
            // Rects de menos de 1 px² (tras el gap) no se emiten, tampoco el pequeño aislado.
            if rw * rh < 1.0 {
                continue;
            }
            let mut rect = Rect {
                x: rx as f32,
                y: ry as f32,
                w: rw as f32,
                h: rh as f32,
                id: it.id,
                depth,
                kind: Kind::File,
                header: false,
                rest_count: 0,
                rest_size: 0,
            };
            if is_rest {
                rect.kind = Kind::Rest;
                rect.rest_count = small_n;
                rect.rest_size = small_sz;
            } else if view.is_dir(it.id) {
                rect.kind = Kind::DirLeaf;
                if depth < self.p.max_depth {
                    let header = rw >= self.p.header_min_w as f64 && rh >= self.p.header_min_h as f64;
                    let (ix, iy, iw, ih) = if header {
                        (
                            rx + self.pad,
                            ry + self.header_h,
                            rw - 2.0 * self.pad,
                            rh - self.header_h - self.pad,
                        )
                    } else {
                        (rx + self.pad, ry + self.pad, rw - 2.0 * self.pad, rh - 2.0 * self.pad)
                    };
                    let mo = self.p.min_open as f64;
                    if iw > 0.0 && ih > 0.0 && iw >= mo && ih >= mo {
                        rect.kind = Kind::Dir;
                        rect.header = header;
                        self.jobs.push(Job {
                            idx: self.out.len() as u32,
                            x: ix,
                            y: iy,
                            w: iw,
                            h: ih,
                        });
                    }
                }
            }
            self.out.push(rect);
            self.kids.push((0, 0));
        }
    }
}

/// Squarified treemap (Bruls et al.): llena (x, y, w, h) con una celda por item, en filas
/// a lo largo del lado corto. Las celdas teselan el rectángulo exactamente.
fn squarify(items: &[Item], total: u64, x: f64, y: f64, w: f64, h: f64, cells: &mut Vec<[f64; 4]>) {
    cells.clear();
    let n = items.len();
    let (mut rx, mut ry, mut rw, mut rh) = (x, y, w, h);
    let mut rem = total;
    let mut i = 0;
    while i < n {
        if !(rw > 0.0 && rh > 0.0) {
            // Sin espacio (solo por redondeo): el resto queda con celdas vacías.
            while cells.len() < n {
                cells.push([rx, ry, 0.0, 0.0]);
            }
            return;
        }
        let long_is_w = rw >= rh;
        let side = if long_is_w { rh } else { rw };
        let side2 = side * side;
        let scale = rw * rh / rem as f64;
        let worst = |sum: f64, mx: f64, mn: f64| {
            let s2 = sum * sum;
            (side2 * mx / s2).max(s2 / (side2 * mn))
        };
        let a0 = items[i].size as f64 * scale;
        let mut sum_sz = items[i].size;
        let (mut mx, mut mn) = (a0, a0);
        let mut cur = worst(a0, a0, a0);
        let mut j = i + 1;
        while j < n {
            let a = items[j].size as f64 * scale;
            let nsum = sum_sz + items[j].size;
            let (nmx, nmn) = (mx.max(a), mn.min(a));
            let nw = worst(nsum as f64 * scale, nmx, nmn);
            if nw > cur {
                break;
            }
            cur = nw;
            sum_sz = nsum;
            mx = nmx;
            mn = nmn;
            j += 1;
        }
        let long = if long_is_w { rw } else { rh };
        let t = if j == n { long } else { (sum_sz as f64 * scale / side).min(long) };
        let mut cum = 0u64;
        let mut prev = 0.0;
        for it in &items[i..j] {
            cum += it.size;
            let end = if cum == sum_sz { side } else { side * (cum as f64 / sum_sz as f64) };
            cells.push(if long_is_w {
                [rx, ry + prev, t, end - prev]
            } else {
                [rx + prev, ry, end - prev, t]
            });
            prev = end;
        }
        if long_is_w {
            rx += t;
            rw -= t;
        } else {
            ry += t;
            rh -= t;
        }
        rem -= sum_sz;
        i = j;
    }
}
