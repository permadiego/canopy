import type { Layout } from './types.ts';
import { KIND_DIR } from './types.ts';

export const MAGIC = 0x59504e43; // "CNPY"
export const HEADER_BYTES = 32;
export const RECT_BYTES = 40;

/** Decodifica el binario de get_layout (CONTRACT.md) a arrays planos. */
export function decodeLayout(buf: ArrayBuffer): Layout {
  const dv = new DataView(buf);
  if (buf.byteLength < HEADER_BYTES) throw new Error('Layout vacío');
  const magic = dv.getUint32(0, true);
  if (magic !== MAGIC) throw new Error('Layout con formato desconocido');
  const version = dv.getUint32(4, true);
  if (version !== 1) throw new Error(`Versión de layout no soportada: ${version}`);
  const n = dv.getUint32(8, true);
  const nl = dv.getUint32(12, true);
  const rootSize = dv.getFloat64(16, true);
  const layoutUs = dv.getUint32(24, true);

  const L: Layout = {
    count: n,
    rootSize,
    layoutUs,
    size: new Float64Array(n),
    x: new Float32Array(n),
    y: new Float32Array(n),
    w: new Float32Array(n),
    h: new Float32Array(n),
    id: new Uint32Array(n),
    cnt: new Uint32Array(n),
    depth: new Uint16Array(n),
    kind: new Uint8Array(n),
    cat: new Uint8Array(n),
    age: new Uint16Array(n),
    flags: new Uint8Array(n),
    labels: new Map(),
    parent: new Int32Array(n),
    branch: new Int32Array(n),
  };

  let o = HEADER_BYTES;
  for (let i = 0; i < n; i++, o += RECT_BYTES) {
    L.size[i] = dv.getFloat64(o, true);
    L.x[i] = dv.getFloat32(o + 8, true);
    L.y[i] = dv.getFloat32(o + 12, true);
    L.w[i] = dv.getFloat32(o + 16, true);
    L.h[i] = dv.getFloat32(o + 20, true);
    L.id[i] = dv.getUint32(o + 24, true);
    L.cnt[i] = dv.getUint32(o + 28, true);
    L.depth[i] = dv.getUint16(o + 32, true);
    L.kind[i] = dv.getUint8(o + 34);
    L.cat[i] = dv.getUint8(o + 35);
    L.age[i] = dv.getUint16(o + 36, true);
    L.flags[i] = dv.getUint8(o + 38);
  }

  const dec = new TextDecoder();
  const bytes = new Uint8Array(buf);
  for (let k = 0; k < nl; k++) {
    if (o + 6 > buf.byteLength) break;
    const idx = dv.getUint32(o, true);
    const len = dv.getUint16(o + 4, true);
    o += 6;
    L.labels.set(idx, dec.decode(bytes.subarray(o, o + len)));
    o += len;
  }

  // Padre (Dir abierto más cercano) y rama, con una pila de profundidad (preorden)
  const stack: number[] = [];
  for (let i = 0; i < n; i++) {
    const d = L.depth[i];
    while (stack.length && L.depth[stack[stack.length - 1]] >= d) stack.pop();
    L.parent[i] = stack.length ? stack[stack.length - 1] : -1;
    L.branch[i] = d <= 1 ? i : L.parent[i] >= 0 ? L.branch[L.parent[i]] : i;
    if (L.kind[i] === KIND_DIR) stack.push(i);
  }
  return L;
}
