// Tipos del contrato IPC (CONTRACT.md)

export type SizeKind = 'logical' | 'allocated';
export type ColorMode = 'folder' | 'type' | 'age' | 'size';
export type Theme = 'dark' | 'light';

export type Phase = 'starting' | 'readingMft' | 'walking' | 'building' | 'done';

export interface Progress {
  phase: Phase;
  files: number;
  dirs: number;
  bytes: number;
  fraction: number; // -1 = desconocido
}

export interface Drive {
  path: string;
  label: string;
  fs: string;
  total: number;
  free: number;
  kind: 'fixed' | 'removable' | 'network' | 'cdrom' | 'other';
}

export interface ScanSummary {
  root: number;
  path: string;
  mode: 'mft' | 'walk';
  files: number;
  dirs: number;
  logical: number;
  allocated: number;
  errors: number;
  elapsedMs: number;
}

export interface LayoutArgs {
  root: number;
  width: number;
  height: number;
  maxDepth: number;
  sizeKind: SizeKind;
  filter: string;
}

export interface NodeInfo {
  id: number;
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  logical: number;
  allocated: number;
  files: number;
  dirs: number;
  mtime: number;
  parent: number;
  parentSize: number;
  ext: string;
  category: number;
  hardlink: boolean;
  unreadable: boolean;
  reparse: boolean;
}

export interface FileEntry {
  id: number;
  name: string;
  path: string;
  size: number;
  ext: string;
  category: number;
  mtime: number;
}

export interface ExtStat {
  ext: string;
  category: number;
  size: number;
  count: number;
}

export interface Crumb {
  id: number;
  name: string;
}

export const KIND_FILE = 0;
export const KIND_DIR = 1;
export const KIND_REST = 2;
export const KIND_DIRLEAF = 3;

export const FLAG_HEADER = 1;
export const FLAG_HARDLINK = 2;
export const FLAG_UNREADABLE = 4;

export const AGE_UNKNOWN = 65535;

/** Layout decodificado: arrays planos (rápidos de recorrer al pintar y en hit test). */
export interface Layout {
  count: number;
  rootSize: number;
  layoutUs: number;
  size: Float64Array;
  x: Float32Array;
  y: Float32Array;
  w: Float32Array;
  h: Float32Array;
  id: Uint32Array;
  cnt: Uint32Array;
  depth: Uint16Array;
  kind: Uint8Array;
  cat: Uint8Array;
  age: Uint16Array;
  flags: Uint8Array;
  labels: Map<number, string>;
  /** Índice del rect Dir que contiene a cada rect (-1 = raíz de la vista). Calculado en la UI. */
  parent: Int32Array;
  /** Rama (índice del rect de profundidad 1 del que desciende). */
  branch: Int32Array;
}
