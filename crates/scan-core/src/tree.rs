//! Árbol compacto (struct-of-arrays) y su construcción a partir de nodos en bruto.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use crate::{flags, NodeId, Phase, Progress, ScanError, ScanMode, ScanStats, SizeKind, Tree, NO_NODE};

pub(crate) const F_PUBLIC: u8 = 0x1F;
pub(crate) const F_DIR: u8 = 0x40;
pub(crate) const F_REMOVED: u8 = 0x80;

/// Nodos en bruto que produce cada motor, en cualquier orden.
#[derive(Default)]
pub(crate) struct Raw {
    pub parent: Vec<u32>,
    pub name_off: Vec<u32>,
    pub name_len: Vec<u16>,
    pub arena: String,
    pub logical: Vec<u64>,
    pub alloc: Vec<u64>,
    pub mtime: Vec<i64>,
    /// Bits públicos + F_DIR.
    pub flags: Vec<u8>,
    /// Vacío, o por nodo: grupo de hard link (registro MFT); NO_NODE = enlace único.
    pub link: Vec<u32>,
}

impl Raw {
    pub fn with_capacity(n: usize, arena: usize) -> Raw {
        Raw {
            parent: Vec::with_capacity(n),
            name_off: Vec::with_capacity(n),
            name_len: Vec::with_capacity(n),
            arena: String::with_capacity(arena),
            logical: Vec::with_capacity(n),
            alloc: Vec::with_capacity(n),
            mtime: Vec::with_capacity(n),
            flags: Vec::with_capacity(n),
            link: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.parent.len()
    }

    /// Añade un nodo con el nombre copiado a la arena.
    pub fn push(&mut self, parent: u32, name: &str, logical: u64, alloc: u64, mtime: i64, fl: u8) -> u32 {
        let off = self.arena.len() as u32;
        self.arena.push_str(name);
        self.push_ref(parent, off, name.len() as u16, logical, alloc, mtime, fl)
    }

    /// Añade un nodo cuyo nombre ya está en la arena.
    #[allow(clippy::too_many_arguments)]
    pub fn push_ref(&mut self, parent: u32, off: u32, len: u16, logical: u64, alloc: u64, mtime: i64, fl: u8) -> u32 {
        let id = self.parent.len() as u32;
        self.parent.push(parent);
        self.name_off.push(off);
        self.name_len.push(len);
        self.logical.push(logical);
        self.alloc.push(alloc);
        self.mtime.push(mtime);
        self.flags.push(fl);
        id
    }
}

pub(crate) struct FinishArgs<'a> {
    pub root: u32,
    pub root_name: String,
    pub root_path: PathBuf,
    pub mode: ScanMode,
    pub errors: u64,
    pub t0: Instant,
    pub progress: &'a (dyn Fn(&Progress) + Sync),
    pub cancel: &'a AtomicBool,
}

fn check(cancel: &AtomicBool) -> Result<(), ScanError> {
    if cancel.load(Ordering::Relaxed) {
        Err(ScanError::Cancelled)
    } else {
        Ok(())
    }
}

/// Construye el árbol definitivo: hijos ordenados, numeración BFS, tamaños agregados.
pub(crate) fn finish(mut raw: Raw, a: FinishArgs) -> Result<Tree, ScanError> {
    let n = raw.len();
    let root = a.root as usize;
    let dbg = std::env::var_os("CANOPY_SCAN_DEBUG").is_some();
    let t_start = Instant::now();
    let lap = |what: &str| {
        if dbg {
            eprintln!("  finish: {what:<10} {:>5} ms", t_start.elapsed().as_millis());
        }
    };
    (a.progress)(&Progress { phase: Phase::Building, files: 0, dirs: 0, bytes: 0, fraction: -1.0 });

    // Hijos en formato CSR (índices en bruto).
    let mut start = vec![0u32; n + 1];
    for i in 0..n {
        let p = raw.parent[i];
        if p != NO_NODE && i != root && p as usize != i {
            start[p as usize + 1] += 1;
        }
    }
    for i in 0..n {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut kids_raw = vec![0u32; start[n] as usize];
    for i in 0..n {
        let p = raw.parent[i];
        if p != NO_NODE && i != root && p as usize != i {
            let f = &mut fill[p as usize];
            kids_raw[*f as usize] = i as u32;
            *f += 1;
        }
    }
    drop(fill);
    check(a.cancel)?;
    lap("csr");

    // Primer BFS (sin ordenar): alcanzables desde la raíz.
    let mut order: Vec<u32> = Vec::with_capacity(n);
    order.push(a.root);
    let mut head = 0;
    while head < order.len() {
        let v = order[head] as usize;
        head += 1;
        if raw.flags[v] & F_DIR != 0 {
            order.extend_from_slice(&kids_raw[start[v] as usize..start[v + 1] as usize]);
        }
    }
    check(a.cancel)?;
    lap("bfs1");

    // Hard links: el primero en orden BFS lleva el tamaño.
    if !raw.link.is_empty() {
        let maxg = raw.link.iter().filter(|&&g| g != NO_NODE).max().copied().unwrap_or(0) as usize;
        let mut seen = vec![false; maxg + 1];
        for &v in &order {
            let g = raw.link[v as usize];
            if g != NO_NODE {
                if seen[g as usize] {
                    raw.flags[v as usize] |= flags::HARDLINK_DUP;
                } else {
                    seen[g as usize] = true;
                }
            }
        }
        raw.link = Vec::new();
    }

    // Agregación en orden inverso (los tamaños de carpeta se acumulan in situ).
    let mut files = vec![0u32; n];
    let mut dirs = vec![0u32; n];
    for &v in &order {
        let v = v as usize;
        if raw.flags[v] & F_DIR != 0 {
            raw.logical[v] = 0;
            raw.alloc[v] = 0;
        } else {
            files[v] = 1;
        }
    }
    for &v in order[1..].iter().rev() {
        let v = v as usize;
        let p = raw.parent[v] as usize;
        let is_dir = raw.flags[v] & F_DIR != 0;
        let dup = raw.flags[v] & flags::HARDLINK_DUP != 0;
        if !dup {
            raw.logical[p] += raw.logical[v];
            raw.alloc[p] += raw.alloc[v];
        }
        files[p] += files[v];
        dirs[p] += dirs[v] + is_dir as u32;
        if raw.mtime[v] > raw.mtime[p] {
            raw.mtime[p] = raw.mtime[v];
        }
    }
    check(a.cancel)?;
    lap("aggregate");

    // Ordenar hijos por tamaño lógico efectivo descendente (en paralelo).
    {
        let eff = |v: u32| -> u64 {
            let v = v as usize;
            if raw.flags[v] & flags::HARDLINK_DUP != 0 { 0 } else { raw.logical[v] }
        };
        let mut slices: Vec<&mut [u32]> = Vec::new();
        let mut rest: &mut [u32] = &mut kids_raw;
        for i in 0..n {
            let len = (start[i + 1] - start[i]) as usize;
            let (s, r) = std::mem::take(&mut rest).split_at_mut(len);
            rest = r;
            if len > 1 {
                slices.push(s);
            }
        }
        slices.par_iter_mut().for_each(|s| {
            s.sort_unstable_by(|&x, &y| eff(y).cmp(&eff(x)).then(x.cmp(&y)));
        });
    }
    check(a.cancel)?;
    lap("sort");

    // Segundo BFS con hijos ordenados: numeración definitiva, hijos contiguos.
    let m = order.len();
    order.clear();
    order.push(a.root);
    let mut parent = Vec::with_capacity(m);
    parent.push(NO_NODE);
    let mut kid_start = vec![0u32; m];
    let mut kid_len = vec![0u32; m];
    let mut head = 0;
    while head < order.len() {
        let v = order[head] as usize;
        if raw.flags[v] & F_DIR != 0 {
            let ks = &kids_raw[start[v] as usize..start[v + 1] as usize];
            kid_start[head] = order.len() as u32;
            kid_len[head] = ks.len() as u32;
            order.extend_from_slice(ks);
            parent.extend(std::iter::repeat_n(head as u32, ks.len()));
        } else {
            kid_start[head] = order.len() as u32;
        }
        head += 1;
    }
    debug_assert_eq!(order.len(), m);
    drop(kids_raw);
    drop(start);
    check(a.cancel)?;
    lap("bfs2");

    // Arrays definitivos (lecturas dispersas: en paralelo).
    let gather = |src: &Vec<u64>| -> Vec<u64> { order.par_iter().map(|&v| src[v as usize]).collect() };
    let t_log = gather(&raw.logical);
    let t_alloc = gather(&raw.alloc);
    let t_mtime: Vec<i64> = order.par_iter().map(|&v| raw.mtime[v as usize]).collect();
    let t_files: Vec<u32> = order.par_iter().map(|&v| files[v as usize]).collect();
    let t_dirs: Vec<u32> = order.par_iter().map(|&v| dirs[v as usize]).collect();
    let t_flags: Vec<u8> = order.par_iter().map(|&v| raw.flags[v as usize]).collect();
    drop(files);
    drop(dirs);
    let mut name_len: Vec<u16> = order.par_iter().map(|&v| raw.name_len[v as usize]).collect();
    name_len[0] = 0;
    let mut name_off = Vec::with_capacity(m);
    let mut acc = 0u32;
    for &l in &name_len {
        name_off.push(acc);
        acc += l as u32;
    }
    let mut names = String::with_capacity(acc as usize);
    for &v in &order[1..] {
        let v = v as usize;
        let off = raw.name_off[v] as usize;
        names.push_str(&raw.arena[off..off + raw.name_len[v] as usize]);
    }
    lap("gather");

    // Extensiones: internado con hash rápido; minúsculas ASCII sin reservar memoria.
    let mut ext_names: Vec<Box<str>> = vec!["".into()];
    let mut ext_map: HashMap<Box<str>, u32, BuildHasherDefault<Fx>> = HashMap::default();
    let mut t_ext = vec![0u32; m];
    let mut big = String::new();
    let mut last: (&str, u32) = ("", 0);
    for k in 1..m {
        if t_flags[k] & F_DIR != 0 {
            continue;
        }
        let off = name_off[k] as usize;
        let nm = &names[off..off + name_len[k] as usize];
        let Some(ext) = ext_of(nm) else { continue };
        if ext == last.0 {
            t_ext[k] = last.1;
            continue;
        }
        let mut small = [0u8; 32];
        let lower: &str = if ext.is_ascii() {
            for (d, s) in small.iter_mut().zip(ext.bytes()) {
                *d = s.to_ascii_lowercase();
            }
            std::str::from_utf8(&small[..ext.len()]).unwrap()
        } else {
            big.clear();
            big.extend(ext.chars().flat_map(char::to_lowercase));
            &big
        };
        let id = match ext_map.get(lower) {
            Some(&id) => id,
            None => {
                let id = ext_names.len() as u32;
                ext_names.push(lower.into());
                ext_map.insert(lower.into(), id);
                id
            }
        };
        t_ext[k] = id;
        last = (ext, id);
    }
    drop(raw);
    lap("arrays");
    names.shrink_to_fit();

    let stats = ScanStats {
        mode: a.mode,
        files: t_files[0] as u64,
        dirs: t_dirs[0] as u64,
        logical: t_log[0],
        allocated: t_alloc[0],
        errors: a.errors,
        elapsed_ms: a.t0.elapsed().as_millis() as u64,
    };
    Ok(Tree {
        root_path: a.root_path,
        root_name: a.root_name,
        stats,
        parent,
        name_off,
        name_len,
        names,
        logical: t_log,
        alloc: t_alloc,
        mtime: t_mtime,
        files: t_files,
        dirs: t_dirs,
        ext: t_ext,
        flags: t_flags,
        kid_start,
        kid_len,
        kids: (0..m as u32).collect(),
        ext_names,
    })
}

/// Hash FxHash (rustc): suficiente para claves cortas internas.
#[derive(Default)]
struct Fx(u64);

impl Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

/// Extensión según Windows: tras el último punto (".gitignore" → "gitignore").
fn ext_of(name: &str) -> Option<&str> {
    let i = name.rfind('.')?;
    let e = &name[i + 1..];
    if e.is_empty() || e.len() > 32 || e.contains(' ') {
        None
    } else {
        Some(e)
    }
}

impl Tree {
    pub(crate) fn remove_impl(&mut self, id: NodeId) {
        let i = id as usize;
        if id == 0 || i >= self.len() || self.flags[i] & F_REMOVED != 0 {
            return;
        }
        let dl = self.size(id, SizeKind::Logical);
        let da = self.size(id, SizeKind::Allocated);
        let df = self.files[i];
        let dd = self.dirs[i] + self.is_dir(id) as u32;

        // Sacarlo de los hijos del padre (conserva el orden).
        let p = self.parent[i] as usize;
        let s = self.kid_start[p] as usize;
        let l = self.kid_len[p] as usize;
        if let Some(pos) = self.kids[s..s + l].iter().position(|&k| k == id) {
            self.kids[s + pos..s + l].rotate_left(1);
            self.kid_len[p] -= 1;
        }

        // Restar en los ancestros y mantener el orden de sus hermanos.
        let mut a = p;
        loop {
            self.logical[a] -= dl;
            self.alloc[a] -= da;
            self.files[a] -= df;
            self.dirs[a] -= dd;
            if a == 0 {
                break;
            }
            let pa = self.parent[a] as usize;
            let s = self.kid_start[pa] as usize;
            let l = self.kid_len[pa] as usize;
            let ks = &mut self.kids[s..s + l];
            if let Some(mut pos) = ks.iter().position(|&k| k as usize == a) {
                while pos + 1 < l {
                    let nx = ks[pos + 1] as usize;
                    let nx_size = if self.flags[nx] & flags::HARDLINK_DUP != 0 { 0 } else { self.logical[nx] };
                    if nx_size > self.logical[a] {
                        ks.swap(pos, pos + 1);
                        pos += 1;
                    } else {
                        break;
                    }
                }
            }
            a = pa;
        }
        self.stats.files -= df as u64;
        self.stats.dirs -= dd as u64;
        self.stats.logical -= dl;
        self.stats.allocated -= da;

        // Marcar el subárbol.
        let mut stack = vec![id];
        while let Some(v) = stack.pop() {
            self.flags[v as usize] |= F_REMOVED;
            stack.extend_from_slice(self.children(v));
        }
    }
    /// Memoria propia del árbol (arrays + nombres), en bytes.
    pub fn heap_bytes(&self) -> usize {
        fn v<T>(x: &Vec<T>) -> usize {
            x.capacity() * std::mem::size_of::<T>()
        }
        v(&self.parent)
            + v(&self.name_off)
            + v(&self.name_len)
            + self.names.capacity()
            + v(&self.logical)
            + v(&self.alloc)
            + v(&self.mtime)
            + v(&self.files)
            + v(&self.dirs)
            + v(&self.ext)
            + v(&self.flags)
            + v(&self.kid_start)
            + v(&self.kid_len)
            + v(&self.kids)
            + self.ext_names.iter().map(|e| e.len() + 16).sum::<usize>()
    }

    /// Comprueba los invariantes del contrato; devuelve el primer fallo.
    pub fn check_invariants(&self) -> Result<(), String> {
        let n = self.len();
        if n == 0 || self.parent[0] != NO_NODE {
            return Err("raíz inválida".into());
        }
        let mut seen_child = vec![false; n];
        for id in 0..n as u32 {
            if id != 0 && self.parent(id) >= id {
                return Err(format!("parent({id}) = {} >= id", self.parent(id)));
            }
            let ks = self.children(id);
            if !self.is_dir(id) && !ks.is_empty() {
                return Err(format!("archivo {id} con hijos"));
            }
            let (mut l, mut al, mut f, mut d) = (0u64, 0u64, 0u64, 0u64);
            let mut mt = if self.is_dir(id) { i64::MIN } else { self.mtime(id) };
            for w in ks.windows(2) {
                if self.size(w[0], SizeKind::Logical) < self.size(w[1], SizeKind::Logical) {
                    return Err(format!("hijos de {id} sin ordenar"));
                }
            }
            for &k in ks {
                if self.parent(k) != id {
                    return Err(format!("hijo {k} de {id} con otro padre"));
                }
                if seen_child[k as usize] {
                    return Err(format!("hijo {k} repetido"));
                }
                seen_child[k as usize] = true;
                l += self.size(k, SizeKind::Logical);
                al += self.size(k, SizeKind::Allocated);
                f += self.file_count(k);
                d += self.dir_count(k) + self.is_dir(k) as u64;
                mt = mt.max(self.mtime(k));
            }
            if self.is_dir(id) && !self.is_removed(id) {
                if l != self.size(id, SizeKind::Logical) || al != self.size(id, SizeKind::Allocated) {
                    return Err(format!("tamaño de {id} no cuadra"));
                }
                if f != self.file_count(id) || d != self.dir_count(id) {
                    return Err(format!("cuentas de {id} no cuadran"));
                }
                if !ks.is_empty() && mt > self.mtime(id) {
                    return Err(format!("mtime de {id} menor que el de un hijo"));
                }
            }
        }
        Ok(())
    }
}
