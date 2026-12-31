// Acceso al backend. En la app usa Tauri; en un navegador normal carga un backend simulado.
import type {
  Crumb,
  Drive,
  ExtStat,
  FileEntry,
  LayoutArgs,
  NodeInfo,
  Progress,
  ScanSummary,
  SizeKind,
} from './types.ts';

export interface Backend {
  listDrives(): Promise<Drive[]>;
  isAdmin(): Promise<boolean>;
  relaunchAdmin(): Promise<void>;
  startScan(path: string, opts: { forceWalk: boolean }, onProgress: (p: Progress) => void): Promise<ScanSummary>;
  cancelScan(): Promise<void>;
  getLayout(args: LayoutArgs): Promise<ArrayBuffer>;
  nodeInfo(id: number, sizeKind: SizeKind, filter: string): Promise<NodeInfo>;
  ancestors(id: number): Promise<Crumb[]>;
  topFiles(root: number, n: number, sizeKind: SizeKind, filter: string): Promise<FileEntry[]>;
  extStats(root: number, n: number, sizeKind: SizeKind, filter: string): Promise<ExtStat[]>;
  openNode(id: number): Promise<void>;
  revealNode(id: number): Promise<void>;
  trashNode(id: number): Promise<{ freed: number }>;
  exportTo(root: number, path: string, format: 'csv' | 'json', sizeKind: SizeKind, filter: string): Promise<{ rows: number }>;
  pickFolder(): Promise<string | null>;
  pickSavePath(format: 'csv' | 'json'): Promise<string | null>;
}

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

function toArrayBuffer(r: unknown): ArrayBuffer {
  if (r instanceof ArrayBuffer) return r;
  if (ArrayBuffer.isView(r)) {
    const v = r as Uint8Array;
    return v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength) as ArrayBuffer;
  }
  if (Array.isArray(r)) return Uint8Array.from(r as number[]).buffer;
  throw new Error('Respuesta de layout no binaria');
}

function errText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

async function tauriBackend(): Promise<Backend> {
  const { invoke, Channel } = await import('@tauri-apps/api/core');
  const dialog = await import('@tauri-apps/plugin-dialog');
  const call = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
    try {
      return await invoke<T>(cmd, args);
    } catch (e) {
      throw new Error(errText(e));
    }
  };
  return {
    listDrives: () => call('list_drives'),
    isAdmin: () => call('is_admin'),
    relaunchAdmin: () => call('relaunch_admin'),
    startScan: (path, opts, onProgress) => {
      const ch = new Channel<Progress>();
      ch.onmessage = onProgress;
      return call('start_scan', { path, opts, onProgress: ch });
    },
    cancelScan: () => call('cancel_scan'),
    getLayout: async (args) => toArrayBuffer(await call<unknown>('get_layout', { args })),
    nodeInfo: (id, sizeKind, filter) => call('node_info', { id, sizeKind, filter }),
    ancestors: (id) => call('ancestors', { id }),
    topFiles: (root, n, sizeKind, filter) => call('top_files', { root, n, sizeKind, filter }),
    extStats: (root, n, sizeKind, filter) => call('ext_stats', { root, n, sizeKind, filter }),
    openNode: (id) => call('open_node', { id }),
    revealNode: (id) => call('reveal_node', { id }),
    trashNode: (id) => call('trash_node', { id }),
    exportTo: (root, path, format, sizeKind, filter) => call('export', { root, path, format, sizeKind, filter }),
    pickFolder: async () => {
      const r = await dialog.open({ directory: true, multiple: false, title: 'Elegir carpeta a analizar' });
      return typeof r === 'string' ? r : null;
    },
    pickSavePath: async (format) => {
      const r = await dialog.save({
        title: 'Exportar',
        defaultPath: `canopy.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      return r ?? null;
    },
  };
}

let backendP: Promise<Backend> | null = null;

export function backend(): Promise<Backend> {
  if (!backendP) {
    backendP = isTauri ? tauriBackend() : import('./mock/backend.ts').then((m) => m.createMockBackend());
  }
  return backendP;
}

export { errText };
