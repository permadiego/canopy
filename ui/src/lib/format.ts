// Formato es-ES

const nf0 = new Intl.NumberFormat('es-ES', { maximumFractionDigits: 0, useGrouping: 'always' });
const nf1 = new Intl.NumberFormat('es-ES', { maximumFractionDigits: 1, useGrouping: 'always' });
const nf2 = new Intl.NumberFormat('es-ES', { maximumFractionDigits: 2, useGrouping: 'always' });
const nf1f = new Intl.NumberFormat('es-ES', { minimumFractionDigits: 1, maximumFractionDigits: 1 });

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/** Bytes en base 1024 con 3 cifras significativas: "345 GB", "89,9 GB", "5,73 MB". */
export function fmtBytes(n: number): string {
  if (!isFinite(n) || n <= 0) return '0 B';
  let u = 0;
  let v = n;
  while (v >= 1024 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  // Evita "1.024 KB": si redondea a 1000+, sube de unidad
  if (v >= 999.5 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  if (u === 0) return `${nf0.format(v)} B`;
  const f = v >= 100 ? nf0 : v >= 10 ? nf1 : nf2;
  return `${f.format(v)} ${UNITS[u]}`;
}

export function fmtInt(n: number): string {
  return nf0.format(n);
}

export function fmtPct(frac: number): string {
  if (!isFinite(frac)) return '—';
  const p = frac * 100;
  if (p > 0 && p < 0.1) return '<0,1 %';
  return `${nf1f.format(p)} %`;
}

export function fmtSeconds(ms: number): string {
  const s = ms / 1000;
  if (s < 10) return `${nf1f.format(s)} s`;
  if (s < 120) return `${nf0.format(s)} s`;
  const m = Math.floor(s / 60);
  return `${m} min ${nf0.format(s - m * 60)} s`;
}

export function fmtMs(ms: number): string {
  return ms < 10 ? `${nf1f.format(ms)} ms` : `${nf0.format(ms)} ms`;
}

export function fmtSpeed(bytesPerSec: number): string {
  return `${fmtBytes(bytesPerSec)}/s`;
}

const rtf = new Intl.RelativeTimeFormat('es', { numeric: 'auto' });
const dtf = new Intl.DateTimeFormat('es-ES', { dateStyle: 'long', timeStyle: 'short' });

/** Fecha relativa a partir de segundos Unix ("hace 3 días"). 0 = desconocida. */
export function fmtRelative(unixSec: number): string {
  if (!unixSec) return 'desconocida';
  return fmtRelativeDays((Date.now() / 1000 - unixSec) / 86400);
}

export function fmtRelativeDays(days: number): string {
  if (days < 1 / 24) return 'hace un momento';
  if (days < 1) return rtf.format(-Math.round(days * 24), 'hour');
  if (days < 30) return rtf.format(-Math.round(days), 'day');
  if (days < 365) return rtf.format(-Math.round(days / 30.44), 'month');
  return rtf.format(-Math.round(days / 365.25), 'year');
}

export function fmtDate(unixSec: number): string {
  if (!unixSec) return 'desconocida';
  return dtf.format(new Date(unixSec * 1000));
}

export function plural(n: number, one: string, many: string): string {
  return `${fmtInt(n)} ${n === 1 ? one : many}`;
}
