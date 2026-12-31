// Filtro del contrato, reimplementado para el backend simulado.

export interface FileLike {
  name: string;
  ext: string; // sin punto, minúsculas
  size: number;
  ageDays: number;
}

export type Pred = (f: FileLike) => boolean;

const SIZE_UNITS: Record<string, number> = { b: 1, kb: 1024, mb: 1024 ** 2, gb: 1024 ** 3, tb: 1024 ** 4 };
const AGE_UNITS: Record<string, number> = { d: 1, w: 7, m: 30, y: 365 };

function cmp(op: string, a: number, b: number): boolean {
  switch (op) {
    case '>': return a > b;
    case '>=': return a >= b;
    case '<': return a < b;
    case '<=': return a <= b;
  }
  return false;
}

/** Devuelve null si no hay filtro; lanza Error con mensaje en español si es inválido. */
export function parseFilter(src: string): Pred | null {
  const toks = src.split(/[;,\s]+/).map((t) => t.trim()).filter(Boolean);
  if (!toks.length) return null;
  const exts: string[] = [];
  const sizes: Pred[] = [];
  const ages: Pred[] = [];
  const names: string[] = [];
  for (const t0 of toks) {
    const t = t0.toLowerCase();
    if (t.startsWith('*.') || (t.startsWith('.') && t.length > 1)) {
      const e = t.replace(/^\*?\./, '');
      if (!e || /[*?]/.test(e)) throw new Error(`Extensión no válida: «${t0}»`);
      exts.push(e);
      continue;
    }
    const m = /^(>=|<=|>|<)(.*)$/.exec(t);
    if (m) {
      const op = m[1];
      const rest = m[2];
      const ms = /^(\d+(?:[.,]\d+)?)\s*(b|kb|mb|gb|tb)$/.exec(rest);
      if (ms) {
        const v = parseFloat(ms[1].replace(',', '.')) * SIZE_UNITS[ms[2]];
        sizes.push((f) => cmp(op, f.size, v));
        continue;
      }
      const ma = /^(\d+(?:[.,]\d+)?)\s*(d|w|m|y)$/.exec(rest);
      if (ma) {
        const v = parseFloat(ma[1].replace(',', '.')) * AGE_UNITS[ma[2]];
        ages.push((f) => cmp(op, f.ageDays, v));
        continue;
      }
      throw new Error(`No entiendo «${t0}»: usa un tamaño (>500MB) o una antigüedad (<6m)`);
    }
    names.push(t);
  }
  const groups: Pred[] = [];
  if (exts.length) groups.push((f) => exts.includes(f.ext));
  if (sizes.length) groups.push((f) => sizes.some((p) => p(f)));
  if (ages.length) groups.push((f) => ages.some((p) => p(f)));
  if (names.length) groups.push((f) => {
    const n = f.name.toLowerCase();
    return names.some((s) => n.includes(s));
  });
  return (f) => groups.every((g) => g(f));
}
