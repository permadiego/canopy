// Pintado del treemap. Los rectángulos se rasterizan en un Uint32Array (ImageData) en px de
// dispositivo; el canvas solo pinta texto encima. Cada fase es una función pequeña para que
// el JIT la optimice. Medido en el navegador de desarrollo (1600×838, dpr 1):
//   fillRect por rect: 27,5 ms / 35 k rects · búfer de píxeles: ~3 ms de rellenos.
import {
  AGE_UNKNOWN_IDX, BRANCH_HUES, MAXD, NB, NCAT, OFF_AGE, OFF_DIR, OFF_FOLDER, OFF_LEAF, OFF_LOOSE, OFF_NEUTRAL,
  OFF_REST, OFF_SIZE, OFF_TYPE, RAMP, ageT, hueIdx, sizeT, type Palette,
} from './colors.ts';
import { fmtBytes, fmtInt } from './format.ts';
import type { ColorMode, Layout } from './types.ts';
import { AGE_UNKNOWN, FLAG_HEADER, KIND_DIR, KIND_DIRLEAF, KIND_FILE, KIND_REST } from './types.ts';

export const HEADER_H = 18;
const FONT = '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';

export interface DrawStats {
  ms: number;
  rects: number;
}

// Subfamilias: una carpeta grande dentro de otra muy grande cambia de tono (análogo al de
// su familia) para que, p. ej., Downloads / AppData / Documents no sean todos "azul Users".
export const SUB_PARENT_MIN = 0.25; // el padre cubre más de esta fracción del mapa
export const SUB_MIN = 0.04; // la carpeta cubre al menos esta fracción del mapa
export const SUB_MAX_OF_PARENT = 0.9; // y menos de esto del padre (evita cadenas de un hijo)
const SUB_OFFSETS = [30, -30, 60, -60, 90, -90, 120, -120];

/**
 * Índice de tono (0..NH-1, pasos de 5°) de cada rect. Cada carpeta de primer nivel abre una
 * familia con el siguiente tono de BRANCH_HUES; los descendientes la heredan salvo las
 * subfamilias (ver arriba; en el 2.º nivel de subfamilia el desplazamiento es la mitad).
 * -1 = Rest de primer nivel (neutro), -2 = archivo suelto de primer nivel.
 */
export function computeHues(L: Layout, mapArea: number): Int16Array {
  const n = L.count;
  const hue = new Int16Array(n);
  const deg = new Float32Array(n);
  const lvl = new Uint8Array(n);
  const subs = new Uint8Array(n);
  const { depth, kind, parent, w, h } = L;
  const pMin = SUB_PARENT_MIN * mapArea;
  const aMin = SUB_MIN * mapArea;
  let ord = 0;
  for (let i = 0; i < n; i++) {
    const p = parent[i];
    if (depth[i] === 1 || p < 0) {
      if (kind[i] === KIND_REST) hue[i] = -1;
      else if (kind[i] === KIND_FILE) hue[i] = -2;
      else {
        deg[i] = BRANCH_HUES[ord++ % NB];
        hue[i] = hueIdx(deg[i]);
      }
      continue;
    }
    deg[i] = deg[p];
    lvl[i] = lvl[p];
    hue[i] = hue[p];
    const k = kind[i];
    if (k === KIND_DIR || k === KIND_DIRLEAF) {
      const aP = w[p] * h[p];
      const a = w[i] * h[i];
      if (aP > pMin && a >= aMin && a < SUB_MAX_OF_PARENT * aP) {
        const off = SUB_OFFSETS[subs[p]++ % SUB_OFFSETS.length] * (lvl[p] === 0 ? 1 : 0.5);
        deg[i] = deg[p] + off;
        lvl[i] = lvl[p] + 1;
        hue[i] = hueIdx(deg[i]);
      }
    }
  }
  return hue;
}

// Tablas precalculadas de rampas (evita log por rect)
const AGE_LUT = new Uint16Array(65536);
for (let d = 0; d < 65536; d++) AGE_LUT[d] = d === AGE_UNKNOWN ? AGE_UNKNOWN_IDX : OFF_AGE + Math.round(Math.max(0, Math.min(1, ageT(d))) * (RAMP - 1));
function sizeIdx(bytes: number) {
  return OFF_SIZE + Math.round(Math.max(0, Math.min(1, sizeT(bytes))) * (RAMP - 1));
}

/** Índice de color de un rect (para uso puntual; el pintado usa computeColors). */
export function colorIndex(L: Layout, i: number, hue: number, mode: ColorMode): number {
  const k = L.kind[i];
  const d = Math.min(L.depth[i], MAXD - 1);
  if (k === KIND_REST) return OFF_REST + hue + 1;
  if (hue === -2 && mode === 'folder') return OFF_LOOSE + (L.cat[i] < NCAT ? L.cat[i] : 12);
  if (hue === -1) return OFF_NEUTRAL;
  if (k === KIND_DIR) return OFF_DIR + hue * MAXD + d;
  if (k === KIND_DIRLEAF) {
    if (mode === 'age') return AGE_LUT[L.age[i]];
    if (mode === 'size') return sizeIdx(L.size[i]);
    return OFF_LEAF + hue * MAXD + d;
  }
  const cat = L.cat[i] < NCAT ? L.cat[i] : 12;
  if (mode === 'type') return OFF_TYPE + cat;
  if (mode === 'age') return AGE_LUT[L.age[i]];
  if (mode === 'size') return sizeIdx(L.size[i]);
  return OFF_FOLDER + hue * NCAT + cat;
}

function computeColors(L: Layout, hue: Int16Array, mode: ColorMode, ci: Uint16Array, C32: Uint32Array, fill: Uint32Array) {
  const n = L.count;
  const kind = L.kind;
  const depth = L.depth;
  const cat = L.cat;
  const age = L.age;
  const m = mode === 'folder' ? 0 : mode === 'type' ? 1 : mode === 'age' ? 2 : 3;
  for (let i = 0; i < n; i++) {
    const k = kind[i];
    const h = hue[i];
    let c: number;
    if (k === KIND_REST) c = OFF_REST + h + 1;
    else if (h === -2 && m === 0) c = OFF_LOOSE + (cat[i] < NCAT ? cat[i] : 12);
    else if (h === -1) c = OFF_NEUTRAL;
    else if (k === KIND_DIR) c = OFF_DIR + h * MAXD + (depth[i] < MAXD ? depth[i] : MAXD - 1);
    else if (m === 2) c = AGE_LUT[age[i]];
    else if (m === 3) c = sizeIdx(L.size[i]);
    else if (k === KIND_DIRLEAF) c = OFF_LEAF + h * MAXD + (depth[i] < MAXD ? depth[i] : MAXD - 1);
    else {
      const ct = cat[i] < NCAT ? cat[i] : 12;
      c = m === 1 ? OFF_TYPE + ct : OFF_FOLDER + h * NCAT + ct;
    }
    ci[i] = c;
    C32[i] = fill[c];
  }
}

function computeCoords(L: Layout, s: number, CW: number, CH: number, X0: Int32Array, Y0: Int32Array, X1: Int32Array, Y1: Int32Array, top: Uint8Array, hs: number, padPx: number) {
  const n = L.count;
  const lx = L.x;
  const ly = L.y;
  const lw = L.w;
  const lh = L.h;
  const kind = L.kind;
  const flags = L.flags;
  for (let i = 0; i < n; i++) {
    // coordenadas >= 0: (v + 0.5) | 0 equivale a Math.round
    const x0 = (lx[i] * s + 0.5) | 0;
    const y0 = (ly[i] * s + 0.5) | 0;
    let x1 = ((lx[i] + lw[i]) * s + 0.5) | 0;
    let y1 = ((ly[i] + lh[i]) * s + 0.5) | 0;
    if (x1 > CW) x1 = CW;
    if (y1 > CH) y1 = CH;
    if (x1 <= x0) x1 = x0 + 1 <= CW ? x0 + 1 : CW;
    if (y1 <= y0) y1 = y0 + 1 <= CH ? y0 + 1 : CH;
    // fuera del lienzo (layout viejo durante un cambio de tamaño): rect vacío
    if (x0 >= CW || y0 >= CH) {
      X0[i] = X1[i] = 0;
      Y0[i] = Y1[i] = 0;
      top[i] = 0;
      continue;
    }
    X0[i] = x0;
    Y0[i] = y0;
    X1[i] = x1;
    Y1[i] = y1;
    top[i] = kind[i] === KIND_DIR ? (flags[i] & FLAG_HEADER ? hs : padPx) : 0;
  }
}

/**
 * Rellena rects en un búfer RGBA de ancho CW. Escritura directa: más rápida que fill() en
 * tramos cortos. Las carpetas abiertas (top[i] > 0) solo pintan su marco (franja superior
 * de top[i] filas, laterales e inferior de `pad`): el interior lo cubren sus hijos y así
 * cada píxel se escribe ~1 vez en vez de una por nivel. Los huecos de 1 px muestran el fondo.
 */
function fillRects(px: Uint32Array, CW: number, X0: Int32Array, Y0: Int32Array, X1: Int32Array, Y1: Int32Array, C: Uint32Array, top: Uint8Array, pad: number, n: number) {
  for (let i = 0; i < n; i++) {
    const x0 = X0[i];
    const x1 = X1[i];
    const y0 = Y0[i];
    const y1 = Y1[i];
    const c = C[i];
    const t = top[i];
    if (t === 0) {
      let o = y0 * CW;
      for (let y = y0; y < y1; y++, o += CW) {
        const e = o + x1;
        for (let x = o + x0; x < e; x++) px[x] = c;
      }
      continue;
    }
    const ya = Math.min(y1, y0 + t);
    const yb = Math.max(ya, y1 - pad);
    const xa = Math.min(x1, x0 + pad);
    const xb = Math.max(xa, x1 - pad);
    let o = y0 * CW;
    for (let y = y0; y < y1; y++, o += CW) {
      if (y < ya || y >= yb) {
        const e = o + x1;
        for (let x = o + x0; x < e; x++) px[x] = c;
      } else {
        for (let x = o + x0, e = o + xa; x < e; x++) px[x] = c;
        for (let x = o + xb, e = o + x1; x < e; x++) px[x] = c;
      }
    }
  }
}

/** Cabeceras y bordes de carpeta, tramas de DirLeaf/Rest y brillo de archivos grandes. */
function decorate(px: Uint32Array, CW: number, L: Layout, X0: Int32Array, Y0: Int32Array, X1: Int32Array, Y1: Int32Array, ci: Uint16Array, hue: Int16Array, pal: Palette, s: number) {
  const n = L.count;
  const kind = L.kind;
  const hs = Math.round(HEADER_H * s);
  const bw = Math.max(1, Math.round(s));
  const step = Math.max(4, Math.round(6 * s));
  const lw = Math.max(1, Math.round(s));
  const big = 24 * s;
  const hatch = pal.hatch32;
  const shine = pal.shine32;
  for (let i = 0; i < n; i++) {
    const k = kind[i];
    const x0 = X0[i];
    const y0 = Y0[i];
    const x1 = X1[i];
    const y1 = Y1[i];
    if (x1 <= x0 || y1 <= y0) continue;
    if (k === KIND_FILE) {
      if (x1 - x0 > big && y1 - y0 > big) {
        const c = shine[ci[i]];
        for (let x = y0 * CW + x0, e = y0 * CW + x1; x < e; x++) px[x] = c;
      }
    } else if (k === KIND_DIR) {
      const hi = Math.max(0, hue[i]) * MAXD + Math.min(L.depth[i], MAXD - 1);
      if (L.flags[i] & FLAG_HEADER) {
        const hc = pal.header32[hi];
        const ye = Math.min(y1, y0 + hs);
        for (let y = y0, o = y0 * CW; y < ye; y++, o += CW) px.fill(hc, o + x0, o + x1);
      }
      const bc = pal.border32[hi];
      for (let t = 0; t < bw; t++) {
        if (y0 + t < y1) px.fill(bc, (y0 + t) * CW + x0, (y0 + t) * CW + x1);
        if (y1 - 1 - t >= y0) px.fill(bc, (y1 - 1 - t) * CW + x0, (y1 - 1 - t) * CW + x1);
      }
      for (let y = y0, o = y0 * CW; y < y1; y++, o += CW) {
        for (let t = 0; t < bw; t++) {
          px[o + x0 + t] = bc;
          px[o + x1 - 1 - t] = bc;
        }
      }
    } else if (x1 - x0 > 3 && y1 - y0 > 3) {
      // DirLeaf / Rest: trama diagonal
      const hc = hatch[ci[i]];
      for (let y = y0, o = y0 * CW; y < y1; y++, o += CW) {
        for (let x = x0 + ((step - ((x0 + y) % step)) % step); x < x1; x += step) {
          for (let t = 0; t < lw && x + t < x1; t++) px[o + x + t] = hc;
        }
      }
    }
  }
}

// Anchos de texto en caché (las etiquetas se repiten entre repintados)
const widthCache = new Map<string, number>();
function measure(ctx: CanvasRenderingContext2D, font: string, s: string): number {
  const key = font + '\u0000' + s;
  let w = widthCache.get(key);
  if (w === undefined) {
    if (widthCache.size > 40000) widthCache.clear();
    w = ctx.measureText(s).width;
    widthCache.set(key, w);
  }
  return w;
}

/** Recorta texto con "…" para que quepa en maxW. `ctx.font` debe ser `font`. */
function fit(ctx: CanvasRenderingContext2D, font: string, s: string, maxW: number): string {
  if (maxW <= 0) return '';
  const full = measure(ctx, font, s);
  if (full <= maxW) return s;
  const ew = measure(ctx, font, '…');
  if (ew > maxW) return '';
  let n = Math.floor((s.length * (maxW - ew)) / full);
  while (n > 0) {
    const t = s.slice(0, n) + '…';
    if (measure(ctx, font, t) <= maxW) return t;
    n--;
  }
  return '';
}

function fonts(s: number) {
  return { head: `600 ${12 * s}px ${FONT}`, file: `400 ${11 * s}px ${FONT}`, small: `400 ${10 * s}px ${FONT}` };
}

// Calentado de glifos: en WebView2 el primer uso de cada glifo en cada tamaño cuesta ~0,3 ms
// (medido: ~36 ms por fuente para ASCII + acentos), lo que llevaba el primer pintado a ~60 ms.
// Se miden todos los caracteres habituales en tiempo ocioso, en trozos cortos.
let WARM_CHARS = '';
for (let k = 0x20; k < 0x7f; k++) WARM_CHARS += String.fromCharCode(k);
WARM_CHARS += 'áéíóúÁÉÍÓÚñÑüÜçÇàèìòùâêîôûäëïöÀÈÒ·…¿¡ºª€°';
const warmed = new Set<string>();
let warmCtx: CanvasRenderingContext2D | null = null;
export function warmText(dpr: number) {
  const todo = Object.values(fonts(dpr)).filter((f) => !warmed.has(f));
  if (!todo.length) return;
  for (const f of todo) warmed.add(f);
  warmCtx ??= document.createElement('canvas').getContext('2d');
  const jobs: [string, string][] = [];
  for (const f of todo) for (let i = 0; i < WARM_CHARS.length; i += 24) jobs.push([f, WARM_CHARS.slice(i, i + 24)]);
  const idle: (cb: () => void) => void = window.requestIdleCallback ? (cb) => window.requestIdleCallback(cb, { timeout: 300 }) : (cb) => setTimeout(cb, 0);
  const step = () => {
    const t = performance.now();
    while (jobs.length && performance.now() - t < 8) {
      const [f, chunk] = jobs.shift()!;
      warmCtx!.font = f;
      warmCtx!.measureText(chunk);
    }
    if (jobs.length) idle(step);
  };
  idle(step);
}

function drawText(ctx: CanvasRenderingContext2D, L: Layout, X0: Int32Array, Y0: Int32Array, X1: Int32Array, Y1: Int32Array, ci: Uint16Array, pal: Palette, s: number) {
  const n = L.count;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.textBaseline = 'alphabetic';
  const pad = Math.round(5 * s);
  const F = fonts(s);
  const fHead = F.head;
  const fHeadSize = F.file;
  const fFile = F.file;
  const fSmall = F.small;
  const by = Math.round(13 * s);

  // Cabeceras de carpeta: nombre (seminegrita) + " · tamaño" (atenuado)
  ctx.font = fHead;
  ctx.fillStyle = pal.headerText;
  const sizes: [number, number, string][] = [];
  for (const [i, name] of L.labels) {
    if (i >= n || L.kind[i] !== KIND_DIR || !(L.flags[i] & FLAG_HEADER)) continue;
    const avail = X1[i] - X0[i] - 2 * pad;
    if (avail < 12 * s) continue;
    const sz = ' · ' + fmtBytes(L.size[i]);
    const szw = sz.length * 6.2 * s; // estimación; se ajusta abajo con la medida real
    const nameW = measure(ctx, fHead, name);
    let t = name;
    let tw = nameW;
    let showSize = nameW + szw <= avail;
    if (!showSize) {
      showSize = avail > szw + 50 * s;
      t = fit(ctx, fHead, name, showSize ? avail - szw : avail);
      if (!t) continue;
      tw = measure(ctx, fHead, t);
    }
    ctx.fillText(t, X0[i] + pad, Y0[i] + by);
    if (showSize) sizes.push([X0[i] + pad + tw, i, sz]);
  }
  ctx.font = fHeadSize;
  ctx.fillStyle = pal.headerTextDim;
  for (const [x, i, sz] of sizes) {
    const room = X1[i] - pad - x;
    const t = fit(ctx, fHeadSize, sz, room);
    if (t.length > 3) ctx.fillText(t, x, Y0[i] + by);
  }

  // Archivos y carpetas cerradas
  const fpad = Math.round(4 * s);
  const second: [number, string][] = [];
  ctx.font = fFile;
  for (const [i, name] of L.labels) {
    if (i >= n) continue;
    const k = L.kind[i];
    if (k !== KIND_FILE && k !== KIND_DIRLEAF) continue;
    const w = X1[i] - X0[i];
    const h = Y1[i] - Y0[i];
    if (h < 14 * s || w < 22 * s) continue;
    const t = fit(ctx, fFile, name, w - 2 * fpad);
    if (!t) continue;
    ctx.fillStyle = pal.textOn[ci[i]];
    ctx.fillText(t, X0[i] + fpad, Y0[i] + Math.round(12 * s));
    if (h >= 30 * s) second.push([i, k === KIND_DIRLEAF ? `${fmtBytes(L.size[i])} · ${fmtInt(L.cnt[i])} arch.` : fmtBytes(L.size[i])]);
  }
  ctx.font = fSmall;
  for (const [i, str] of second) {
    const t = fit(ctx, fSmall, str, X1[i] - X0[i] - 2 * fpad);
    if (!t) continue;
    ctx.fillStyle = pal.textDimOn[ci[i]];
    ctx.fillText(t, X0[i] + fpad, Y0[i] + Math.round(25 * s));
  }

  // Rest: "N elementos"
  ctx.fillStyle = pal.restText;
  for (let i = 0; i < n; i++) {
    if (L.kind[i] !== KIND_REST || X1[i] - X0[i] < 70 * s || Y1[i] - Y0[i] < 16 * s) continue;
    const t = fit(ctx, fSmall, `${fmtInt(L.cnt[i])} elementos`, X1[i] - X0[i] - 2 * fpad);
    if (t) ctx.fillText(t, X0[i] + fpad, Y0[i] + Math.round(12 * s));
  }
}

export class Renderer {
  base: HTMLCanvasElement;
  over: HTMLCanvasElement;
  bctx: CanvasRenderingContext2D;
  octx: CanvasRenderingContext2D;
  dpr = 1;
  cssW = 0;
  cssH = 0;
  hue: Int16Array = new Int16Array(0);
  laps: number[] = [];
  private img: ImageData | null = null;
  private px: Uint32Array = new Uint32Array(0);

  constructor(base: HTMLCanvasElement, over: HTMLCanvasElement) {
    this.base = base;
    this.over = over;
    this.bctx = base.getContext('2d', { alpha: false })!;
    this.octx = over.getContext('2d')!;
  }

  resize(cssW: number, cssH: number, dpr: number) {
    this.cssW = cssW;
    this.cssH = cssH;
    this.dpr = dpr;
    for (const c of [this.base, this.over]) {
      c.width = Math.max(1, Math.round(cssW * dpr));
      c.height = Math.max(1, Math.round(cssH * dpr));
    }
    this.img = null;
  }

  draw(L: Layout | null, pal: Palette, mode: ColorMode): DrawStats {
    const t0 = performance.now();
    const laps = [t0];
    const ctx = this.bctx;
    const s = this.dpr;
    const CW = this.base.width;
    const CH = this.base.height;
    if (!this.img || this.img.width !== CW || this.img.height !== CH) {
      this.img = ctx.createImageData(CW, CH);
      this.px = new Uint32Array(this.img.data.buffer);
    }
    const px = this.px;
    px.fill(pal.bg32);
    if (!L || !L.count) {
      ctx.putImageData(this.img, 0, 0);
      this.laps = laps;
      return { ms: performance.now() - t0, rects: 0 };
    }

    const n = L.count;
    const hue = (this.hue = computeHues(L, this.cssW * this.cssH));
    const X0 = new Int32Array(n);
    const Y0 = new Int32Array(n);
    const X1 = new Int32Array(n);
    const Y1 = new Int32Array(n);
    const top = new Uint8Array(n);
    const ci = new Uint16Array(n);
    const C32 = new Uint32Array(n);
    const padPx = Math.max(1, Math.round(2 * s));
    laps.push(performance.now());
    computeCoords(L, s, CW, CH, X0, Y0, X1, Y1, top, Math.round(HEADER_H * s), padPx);
    computeColors(L, hue, mode, ci, C32, pal.fill32);
    laps.push(performance.now());
    fillRects(px, CW, X0, Y0, X1, Y1, C32, top, padPx, n);
    laps.push(performance.now());
    decorate(px, CW, L, X0, Y0, X1, Y1, ci, hue, pal, s);
    laps.push(performance.now());
    ctx.putImageData(this.img, 0, 0);
    laps.push(performance.now());
    drawText(ctx, L, X0, Y0, X1, Y1, ci, pal, s);
    laps.push(performance.now());
    this.laps = laps;
    return { ms: performance.now() - t0, rects: n };
  }

  /** Capa superpuesta: hover, carpeta contenedora y selección. */
  drawOverlay(L: Layout | null, pal: Palette, hover: number, selected: number, selectedExact: boolean) {
    const ctx = this.octx;
    const s = this.dpr;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.over.width, this.over.height);
    if (!L) return;
    const box = (i: number, lw: number, color: string, dash: number[] | null = null) => {
      if (i < 0 || i >= L.count) return;
      const x0 = Math.round(L.x[i] * s);
      const y0 = Math.round(L.y[i] * s);
      const x1 = Math.round((L.x[i] + L.w[i]) * s);
      const y1 = Math.round((L.y[i] + L.h[i]) * s);
      const w = Math.max(1, Math.round(lw * s));
      ctx.strokeStyle = color;
      ctx.lineWidth = w;
      ctx.setLineDash(dash ? dash.map((d) => d * s) : []);
      ctx.strokeRect(x0 + w / 2, y0 + w / 2, Math.max(1, x1 - x0 - w), Math.max(1, y1 - y0 - w));
    };
    if (hover >= 0) {
      const p = L.kind[hover] === KIND_DIR ? hover : L.parent[hover];
      if (p >= 0 && p !== hover) box(p, 2, pal.accentSoft);
    }
    if (selected >= 0) {
      box(selected, 3.5, 'rgba(0,0,0,0.6)');
      box(selected, 2.5, pal.accent, selectedExact ? null : [5, 3]);
    }
    if (hover >= 0) box(hover, 2, pal.hover);
  }
}

/** Último rect que contiene el punto (preorden ⇒ el más profundo). */
export function hitTest(L: Layout | null, x: number, y: number): number {
  if (!L) return -1;
  for (let i = L.count - 1; i >= 0; i--) {
    const rx = L.x[i];
    const ry = L.y[i];
    if (x >= rx && y >= ry && x < rx + L.w[i] && y < ry + L.h[i]) return i;
  }
  return -1;
}
