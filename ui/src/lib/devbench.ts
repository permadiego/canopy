// Solo desarrollo: layout sintético de ~80 k rects para medir el pintado.
import type { Layout } from './types.ts';

export function syntheticLayout(W: number, H: number, cols = 25, rows = 16, perDir = 200): Layout {
  const n = cols * rows * (perDir + 1);
  const L: Layout = {
    count: 0, rootSize: 0, layoutUs: 0,
    size: new Float64Array(n), x: new Float32Array(n), y: new Float32Array(n), w: new Float32Array(n), h: new Float32Array(n),
    id: new Uint32Array(n), cnt: new Uint32Array(n), depth: new Uint16Array(n), kind: new Uint8Array(n), cat: new Uint8Array(n),
    age: new Uint16Array(n), flags: new Uint8Array(n), labels: new Map(), parent: new Int32Array(n), branch: new Int32Array(n),
  };
  const cw = W / cols;
  const ch = H / rows;
  let k = 0;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const d = k;
      L.x[d] = c * cw; L.y[d] = r * ch; L.w[d] = cw - 1; L.h[d] = ch - 1;
      L.kind[d] = 1; L.depth[d] = 1; L.flags[d] = 1; L.cat[d] = 255; L.parent[d] = -1; L.branch[d] = d;
      L.size[d] = 1e9; L.id[d] = d;
      L.labels.set(d, `carpeta ${d}`);
      k++;
      // hijos en rejilla dentro del interior
      const ix = L.x[d] + 2;
      const iy = L.y[d] + 18;
      const iw = L.w[d] - 4;
      const ih = L.h[d] - 20;
      const gc = Math.ceil(Math.sqrt((perDir * iw) / ih));
      const gr = Math.ceil(perDir / gc);
      for (let j = 0; j < perDir; j++) {
        const f = k++;
        const fx = j % gc;
        const fy = Math.floor(j / gc);
        L.x[f] = ix + (fx * iw) / gc; L.y[f] = iy + (fy * ih) / gr;
        L.w[f] = Math.max(1, iw / gc - 1); L.h[f] = Math.max(1, ih / gr - 1);
        L.kind[f] = 0; L.depth[f] = 2; L.cat[f] = j % 13; L.age[f] = j * 7; L.parent[f] = d; L.branch[f] = d;
        L.size[f] = 1e9 / perDir; L.id[f] = f; L.cnt[f] = 1;
      }
    }
  }
  L.count = k;
  L.rootSize = rows * cols * 1e9;
  return L;
}
