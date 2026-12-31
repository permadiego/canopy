// Layout squarified anidado en JS con la misma semántica que crates/treemap y el mismo
// formato binario que get_layout. Solo para el backend simulado.
import { HEADER_BYTES, MAGIC, RECT_BYTES } from '../layoutFormat.ts';
import type { MockTree } from './tree.ts';

export interface Agg {
  size: Float64Array;
  files: Uint32Array;
  dirs: Uint32Array;
}

export interface LParams {
  width: number;
  height: number;
  maxDepth: number;
  headerH: number;
  headerMinW: number;
  headerMinH: number;
  pad: number;
  gap: number;
  minOpen: number;
  minItemArea: number;
  maxRects: number;
}

export const DEFAULT_PARAMS: Omit<LParams, 'width' | 'height' | 'maxDepth'> = {
  headerH: 18,
  headerMinW: 56,
  headerMinH: 36,
  pad: 2,
  gap: 1,
  minOpen: 10,
  minItemArea: 24,
  maxRects: 80_000,
};

const K_FILE = 0;
const K_DIR = 1;
const K_REST = 2;
const K_LEAF = 3;

/** Lista de rects en arrays crecientes. */
class Out {
  size: number[] = [];
  x: number[] = [];
  y: number[] = [];
  w: number[] = [];
  h: number[] = [];
  id: number[] = [];
  cnt: number[] = [];
  depth: number[] = [];
  kind: number[] = [];
  cat: number[] = [];
  age: number[] = [];
  flags: number[] = [];
  labels: [number, string][] = [];
  get n() {
    return this.size.length;
  }
  push(size: number, x: number, y: number, w: number, h: number, id: number, cnt: number, depth: number, kind: number, cat: number, age: number, flags: number) {
    this.size.push(size);
    this.x.push(x);
    this.y.push(y);
    this.w.push(w);
    this.h.push(h);
    this.id.push(id);
    this.cnt.push(cnt);
    this.depth.push(depth);
    this.kind.push(kind);
    this.cat.push(cat);
    this.age.push(age);
    this.flags.push(flags);
    return this.size.length - 1;
  }
}

interface Item {
  id: number; // -1 = Rest
  size: number;
  restCount: number;
}

/** Squarified (Bruls et al.). `areas` en orden descendente; devuelve celdas [x,y,w,h]. */
function squarify(areas: number[], x: number, y: number, w: number, h: number): number[][] {
  const out: number[][] = [];
  let i = 0;
  const n = areas.length;
  while (i < n) {
    if (w <= 0 || h <= 0) {
      for (; i < n; i++) out.push([x, y, 0, 0]);
      break;
    }
    const short = Math.min(w, h);
    const s2 = short * short;
    let sum = 0;
    let best = Infinity;
    let j = i;
    while (j < n) {
      const s = sum + areas[j];
      const rmax = areas[i];
      const rmin = areas[j];
      const worst = Math.max((s2 * rmax) / (s * s), (s * s) / (s2 * rmin));
      if (worst > best) break;
      best = worst;
      sum = s;
      j++;
    }
    if (j === i) j = i + 1;
    if (w >= h) {
      // columna a la izquierda
      const cw = Math.min(w, sum / h);
      let yy = y;
      for (let k = i; k < j; k++) {
        const ch = k === j - 1 ? y + h - yy : areas[k] / cw;
        out.push([x, yy, cw, ch]);
        yy += ch;
      }
      x += cw;
      w -= cw;
    } else {
      const rh = Math.min(h, sum / w);
      let xx = x;
      for (let k = i; k < j; k++) {
        const cw = k === j - 1 ? x + w - xx : areas[k] / rh;
        out.push([xx, y, cw, rh]);
        xx += cw;
      }
      y += rh;
      h -= rh;
    }
    i = j;
  }
  return out;
}

export function computeLayout(t: MockTree, agg: Agg, root: number, p: LParams): Out {
  const out = new Out();
  const nowS = t.now;
  const ageOf = (id: number) => {
    const m = t.mtime[id];
    if (!m) return 65535;
    return Math.max(0, Math.min(65534, Math.floor((nowS - m) / 86400)));
  };

  const place = (dirId: number, x: number, y: number, w: number, h: number, depth: number) => {
    if (out.n >= p.maxRects) return;
    const kids = t.children[dirId].filter((c) => !t.removed[c] && agg.size[c] > 0);
    if (!kids.length) return;
    kids.sort((a, b) => agg.size[b] - agg.size[a]);
    let total = 0;
    for (const c of kids) total += agg.size[c];
    const area = w * h;
    if (area <= 0 || total <= 0) return;
    const scale = area / total;
    const items: Item[] = [];
    let restSize = 0;
    let restCount = 0;
    for (const c of kids) {
      if (agg.size[c] * scale >= p.minItemArea) items.push({ id: c, size: agg.size[c], restCount: 0 });
      else {
        restSize += agg.size[c];
        restCount++;
      }
    }
    if (restCount) items.push({ id: -1, size: restSize, restCount });
    const cells = squarify(items.map((it) => it.size * scale), x, y, w, h);
    for (let k = 0; k < items.length; k++) {
      if (out.n >= p.maxRects) return;
      const it = items[k];
      let [cx, cy, cw, ch] = cells[k];
      if (cw - p.gap >= 1) cw -= p.gap;
      if (ch - p.gap >= 1) ch -= p.gap;
      if (cw <= 0 || ch <= 0) continue;
      if (it.id < 0) {
        out.push(it.size, cx, cy, cw, ch, dirId, it.restCount, depth, K_REST, 255, 65535, 0);
        continue;
      }
      const id = it.id;
      if (!t.isDir[id]) {
        const flags = (t.hardlink[id] ? 2 : 0) | (t.unreadable[id] ? 4 : 0);
        const ri = out.push(it.size, cx, cy, cw, ch, id, 1, depth, K_FILE, t.cat[id], ageOf(id), flags);
        if (cw >= 40 && ch >= 14) out.labels.push([ri, t.name[id]]);
        continue;
      }
      const flagsU = t.unreadable[id] ? 4 : 0;
      const header = cw >= p.headerMinW && ch >= p.headerMinH;
      const top = header ? p.headerH : p.pad;
      const iw = cw - 2 * p.pad;
      const ih = ch - top - p.pad;
      if (depth >= p.maxDepth || iw < p.minOpen || ih < p.minOpen) {
        const ri = out.push(it.size, cx, cy, cw, ch, id, agg.files[id], depth, K_LEAF, 255, ageOf(id), flagsU);
        if (cw >= 40 && ch >= 14) out.labels.push([ri, t.name[id]]);
        continue;
      }
      const ri = out.push(it.size, cx, cy, cw, ch, id, agg.files[id], depth, K_DIR, 255, ageOf(id), flagsU | (header ? 1 : 0));
      if (header) out.labels.push([ri, t.name[id]]);
      place(id, cx + p.pad, cy + top, iw, ih, depth + 1);
    }
  };

  if (t.isDir[root]) place(root, 0, 0, p.width, p.height, 1);
  return out;
}

export function encodeLayout(o: Out, rootSize: number, layoutUs: number): ArrayBuffer {
  const enc = new TextEncoder();
  const lbl = o.labels.map(([i, s]) => [i, enc.encode(s)] as const);
  let lblBytes = 0;
  for (const [, b] of lbl) lblBytes += 6 + b.length;
  const n = o.n;
  const buf = new ArrayBuffer(HEADER_BYTES + n * RECT_BYTES + lblBytes);
  const dv = new DataView(buf);
  dv.setUint32(0, MAGIC, true);
  dv.setUint32(4, 1, true);
  dv.setUint32(8, n, true);
  dv.setUint32(12, lbl.length, true);
  dv.setFloat64(16, rootSize, true);
  dv.setUint32(24, layoutUs, true);
  let off = HEADER_BYTES;
  for (let i = 0; i < n; i++, off += RECT_BYTES) {
    dv.setFloat64(off, o.size[i], true);
    dv.setFloat32(off + 8, o.x[i], true);
    dv.setFloat32(off + 12, o.y[i], true);
    dv.setFloat32(off + 16, o.w[i], true);
    dv.setFloat32(off + 20, o.h[i], true);
    dv.setUint32(off + 24, o.id[i], true);
    dv.setUint32(off + 28, o.cnt[i], true);
    dv.setUint16(off + 32, o.depth[i], true);
    dv.setUint8(off + 34, o.kind[i]);
    dv.setUint8(off + 35, o.cat[i]);
    dv.setUint16(off + 36, o.age[i], true);
    dv.setUint8(off + 38, o.flags[i]);
  }
  const u8 = new Uint8Array(buf);
  for (const [i, b] of lbl) {
    dv.setUint32(off, i, true);
    dv.setUint16(off + 4, b.length, true);
    u8.set(b, off + 6);
    off += 6 + b.length;
  }
  return buf;
}
