// Paletas del mapa. Todo color de canvas sale de aquí (tablas precalculadas por tema).
// Los rellenos van como Uint32 RGBA (little-endian) para pintar directamente en ImageData.
import { CATEGORIES } from './categories.ts';
import type { Theme } from './types.ts';

/** Tonos por rama de primer nivel, ordenados para que vecinos (mayor primero) contrasten. */
export const BRANCH_HUES = [212, 30, 148, 350, 266, 186, 46, 318, 96, 8];
export const NB = BRANCH_HUES.length;
/** Las tablas de color van por tono en pasos de 5° (72 tonos): ramas y subfamilias. */
export const HUE_STEP = 5;
export const NH = 360 / HUE_STEP;
export function hueIdx(deg: number): number {
  return ((Math.round(deg / HUE_STEP) % NH) + NH) % NH;
}
export const MAXD = 16;
export const NCAT = 13;
export const RAMP = 32;

// Variación por categoría en modo Carpeta: [desplazamiento de tono, de luminosidad]
const CAT_VAR: [number, number][] = [
  [0, -4], [-8, 8], [10, 4], [6, -8], [-4, 12], [12, -12], [-12, 0], [4, -2], [-6, -14], [8, 6], [0, 16], [0, -18], [0, -6],
];

export const OFF_FOLDER = 0;
export const OFF_TYPE = OFF_FOLDER + NH * NCAT;
export const OFF_AGE = OFF_TYPE + NCAT;
export const AGE_UNKNOWN_IDX = OFF_AGE + RAMP;
export const OFF_SIZE = AGE_UNKNOWN_IDX + 1;
export const OFF_DIR = OFF_SIZE + RAMP;
export const OFF_LEAF = OFF_DIR + NH * MAXD;
export const OFF_REST = OFF_LEAF + NH * MAXD; // + (tono + 1); 0 = neutro
export const OFF_NEUTRAL = OFF_REST + NH + 1;
/** Archivos sueltos en el primer nivel (modo Carpeta): color de categoría apagado. */
export const OFF_LOOSE = OFF_NEUTRAL + 1;
export const NCOLORS = OFF_LOOSE + NCAT;

export interface Palette {
  theme: Theme;
  bg32: number;
  fill32: Uint32Array; // NCOLORS
  hatch32: Uint32Array; // trama sobre cada fill (DirLeaf / Rest)
  shine32: Uint32Array; // brillo superior sobre cada fill
  border32: Uint32Array; // NH*MAXD
  header32: Uint32Array; // NH*MAXD
  textOn: string[]; // color de texto legible sobre cada fill
  textDimOn: string[];
  headerText: string;
  headerTextDim: string;
  hover: string;
  accent: string;
  accentSoft: string;
  restText: string;
}

type HSL = [number, number, number];
type RGB = [number, number, number];

function hslToRgb([h, s, l]: HSL): RGB {
  h = ((h % 360) + 360) % 360;
  s = Math.max(0, Math.min(100, s)) / 100;
  l = Math.max(0, Math.min(100, l)) / 100;
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)];
}

function pack([r, g, b]: RGB): number {
  return ((255 << 24) | (b << 16) | (g << 8) | r) >>> 0;
}

function mix(a: RGB, b: RGB, t: number): RGB {
  return [Math.round(a[0] + (b[0] - a[0]) * t), Math.round(a[1] + (b[1] - a[1]) * t), Math.round(a[2] + (b[2] - a[2]) * t)];
}

function luminance([r, g, b]: RGB): number {
  const lin = (c: number) => {
    c /= 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function parseColor(s: string, fb: RGB): RGB {
  const m = /^#([0-9a-f]{6})$/i.exec(s.trim());
  if (!m) return fb;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hexToHsl(hex: string): HSL {
  const [R, G, B] = parseColor(hex, [128, 128, 128]);
  const r = R / 255;
  const g = G / 255;
  const b = B / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
  }
  return [h, s * 100, l * 100];
}

function cssHsl([h, s, l]: HSL): string {
  return `hsl(${((h % 360) + 360) % 360} ${s}% ${l}%)`;
}

function lerpHsl(stops: HSL[], t: number): HSL {
  t = Math.max(0, Math.min(1, t));
  const seg = t * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(seg));
  const f = seg - i;
  const a = stops[i];
  const b = stops[i + 1];
  let dh = b[0] - a[0];
  if (dh > 180) dh -= 360;
  if (dh < -180) dh += 360;
  return [a[0] + dh * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
}

const AGE_STOPS: Record<Theme, HSL[]> = {
  dark: [[52, 95, 60], [160, 55, 44], [215, 45, 36], [240, 20, 22]],
  light: [[28, 95, 52], [170, 50, 48], [210, 40, 66], [220, 15, 84]],
};
const SIZE_STOPS: Record<Theme, HSL[]> = {
  dark: [[250, 40, 26], [200, 60, 38], [160, 60, 44], [60, 90, 58]],
  light: [[225, 35, 84], [195, 55, 64], [150, 50, 50], [15, 85, 52]],
};

export function ageT(days: number): number {
  return Math.log1p(Math.max(0, days)) / Math.log1p(3650);
}
export function sizeT(bytes: number): number {
  // 4 KB → 16 GB en escala log2
  return (Math.log2(Math.max(1, bytes)) - 12) / (34 - 12);
}

/** Gradiente CSS para la leyenda. */
export function rampCss(kind: 'age' | 'size', theme: Theme): string {
  const st = kind === 'age' ? AGE_STOPS[theme] : SIZE_STOPS[theme];
  const parts: string[] = [];
  for (let i = 0; i <= 8; i++) parts.push(cssHsl(lerpHsl(st, i / 8)));
  return `linear-gradient(90deg, ${parts.join(', ')})`;
}

export function buildPalette(theme: Theme, css: CSSStyleDeclaration): Palette {
  const dark = theme === 'dark';
  const v = (name: string, fb: string) => css.getPropertyValue(name).trim() || fb;
  const fills: HSL[] = new Array(NCOLORS);
  const border32 = new Uint32Array(NH * MAXD);
  const header32 = new Uint32Array(NH * MAXD);

  for (let b = 0; b < NH; b++) {
    const h = b * HUE_STEP;
    for (let c = 0; c < NCAT; c++) {
      const [dh, dl] = CAT_VAR[c];
      fills[OFF_FOLDER + b * NCAT + c] = dark ? [h + dh, 52, 47 + dl * 0.8] : [h + dh, 58, 62 + dl * 0.7];
    }
    for (let d = 0; d < MAXD; d++) {
      const k = Math.max(0, d - 1);
      const lf = dark ? Math.max(7, 19 - 2.2 * k) : Math.min(97, 87 + 1.6 * k);
      fills[OFF_DIR + b * MAXD + d] = [h, dark ? 20 : 30, lf];
      border32[b * MAXD + d] = pack(hslToRgb([h, dark ? 32 : 30, dark ? lf + 17 : lf - 32]));
      header32[b * MAXD + d] = pack(hslToRgb([h, dark ? 40 : 52, dark ? Math.max(20, 31 - 1.8 * k) : Math.min(88, 75 + 2 * k)]));
      fills[OFF_LEAF + b * MAXD + d] = dark ? [h, 36, Math.max(36, 44 - 0.8 * k)] : [h, 40, Math.min(76, 66 + 1 * k)];
    }
    fills[OFF_REST + b + 1] = dark ? [h, 12, 22] : [h, 14, 84];
  }
  fills[OFF_REST] = dark ? [220, 8, 21] : [220, 10, 85];
  for (let c = 0; c < NCAT; c++) {
    const base = hexToHsl(CATEGORIES[c].color);
    fills[OFF_TYPE + c] = dark ? base : [base[0], base[1], Math.min(base[2] + 4, 70)];
    fills[OFF_LOOSE + c] = dark ? [base[0], base[1] * 0.55, Math.max(40, Math.min(54, base[2]))] : [base[0], base[1] * 0.55, Math.max(58, Math.min(68, base[2] + 6))];
  }
  for (let i = 0; i < RAMP; i++) {
    fills[OFF_AGE + i] = lerpHsl(AGE_STOPS[theme], i / (RAMP - 1));
    fills[OFF_SIZE + i] = lerpHsl(SIZE_STOPS[theme], i / (RAMP - 1));
  }
  fills[AGE_UNKNOWN_IDX] = dark ? [220, 6, 34] : [220, 6, 74];
  fills[OFF_NEUTRAL] = dark ? [220, 8, 30] : [220, 8, 74];

  const rgb = fills.map(hslToRgb);
  const fill32 = new Uint32Array(NCOLORS);
  const hatch32 = new Uint32Array(NCOLORS);
  const shine32 = new Uint32Array(NCOLORS);
  const BLACK: RGB = [0, 0, 0];
  const WHITE: RGB = [255, 255, 255];
  for (let i = 0; i < NCOLORS; i++) {
    fill32[i] = pack(rgb[i]);
    const isRest = i >= OFF_REST && i < OFF_NEUTRAL;
    // trama: en Rest (oscuro) aclara; en el resto oscurece
    hatch32[i] = pack(isRest && dark ? mix(rgb[i], WHITE, 0.11) : mix(rgb[i], BLACK, dark ? 0.2 : 0.13));
    shine32[i] = pack(mix(rgb[i], WHITE, dark ? 0.1 : 0.35));
  }

  const darkText = '#14171c';
  const lightText = '#f3f5f8';
  const textOn = rgb.map((c) => (luminance(c) > 0.33 ? darkText : lightText));
  const textDimOn = rgb.map((c) => (luminance(c) > 0.33 ? 'rgba(20,23,28,0.62)' : 'rgba(243,245,248,0.64)'));

  return {
    theme,
    bg32: pack(parseColor(v('--map-bg', ''), dark ? [11, 13, 16] : [221, 225, 231])),
    fill32,
    hatch32,
    shine32,
    border32,
    header32,
    textOn,
    textDimOn,
    headerText: dark ? '#f1f3f7' : '#161a20',
    headerTextDim: dark ? 'rgba(241,243,247,0.58)' : 'rgba(22,26,32,0.6)',
    hover: dark ? '#ffffff' : '#0b0d10',
    accent: v('--accent', dark ? '#4da3ff' : '#0a66d8'),
    accentSoft: v('--accent-soft', dark ? 'rgba(77,163,255,0.7)' : 'rgba(10,102,216,0.7)'),
    restText: dark ? 'rgba(220,225,232,0.6)' : 'rgba(30,35,42,0.62)',
  };
}

export function branchCss(idx: number, theme: Theme): string {
  const h = idx * HUE_STEP;
  return cssHsl(theme === 'dark' ? [h, 52, 50] : [h, 58, 55]);
}
