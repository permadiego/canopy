// Estado global de la app (Svelte 5 runes).
import { backend, errText, type Backend } from './api.ts';
import { decodeLayout } from './layoutFormat.ts';
import { fmtBytes, fmtInt } from './format.ts';
import type {
  ColorMode, Crumb, Drive, ExtStat, FileEntry, Layout, NodeInfo, Progress, ScanSummary, SizeKind, Theme,
} from './types.ts';
import { KIND_REST } from './types.ts';

const LS = 'canopy.';
function load<T>(key: string, fb: T, ok: (v: unknown) => boolean): T {
  try {
    const raw = localStorage.getItem(LS + key);
    if (raw == null) return fb;
    const v = JSON.parse(raw);
    return ok(v) ? (v as T) : fb;
  } catch {
    return fb;
  }
}
function save(key: string, v: unknown) {
  try {
    localStorage.setItem(LS + key, JSON.stringify(v));
  } catch {
    /* sin almacenamiento: no pasa nada */
  }
}

export type PanelTab = 'details' | 'top' | 'ext';

export interface Toast {
  id: number;
  text: string;
  kind: 'info' | 'error';
}

export interface MenuState {
  x: number;
  y: number;
  index: number; // rect
  id: number;
  isRest: boolean;
  isDir: boolean;
}

class AppState {
  api: Backend | null = null;

  // Ajustes persistentes
  theme = $state<Theme>(load<Theme>('theme', 'dark', (v) => v === 'dark' || v === 'light'));
  colorMode = $state<ColorMode>(load<ColorMode>('colorMode', 'folder', (v) => ['folder', 'type', 'age', 'size'].includes(v as string)));
  sizeKind = $state<SizeKind>(load<SizeKind>('sizeKind', 'logical', (v) => v === 'logical' || v === 'allocated'));
  depth = $state<number>(load<number>('depth', 10, (v) => typeof v === 'number' && v >= 1 && v <= 12));
  forceWalk = $state<boolean>(load<boolean>('forceWalk', false, (v) => typeof v === 'boolean'));
  panelOpen = $state<boolean>(load<boolean>('panelOpen', false, (v) => typeof v === 'boolean'));
  panelTab = $state<PanelTab>(load<PanelTab>('panelTab', 'details', (v) => ['details', 'top', 'ext'].includes(v as string)));

  // Sistema
  drives = $state<Drive[]>([]);
  admin = $state(true);
  adminDismissed = $state(false);
  target = $state<string>('');

  // Escaneo
  scanning = $state(false);
  progress = $state<Progress | null>(null);
  scanStart = 0;
  summary = $state<ScanSummary | null>(null);
  treeVersion = $state(0);

  // Vista
  viewRoot = $state(-1);
  crumbs = $state<Crumb[]>([]);
  filter = $state('');
  filterError = $state<string | null>(null);
  mapW = $state(0);
  mapH = $state(0);
  layout = $state.raw<Layout | null>(null);
  layoutMs = $state(0);
  layoutLoading = $state(false);
  drawMs = $state(0);

  // Interacción
  hoverIndex = $state(-1);
  hoverInfo = $state<NodeInfo | null>(null);
  selectedId = $state<number | null>(null);
  selectedInfo = $state<NodeInfo | null>(null);
  selectedChain = $state<number[]>([]);
  menu = $state<MenuState | null>(null);
  confirmTrash = $state<NodeInfo | null>(null);
  trashing = $state(false);
  toasts = $state<Toast[]>([]);
  depthFlash = $state(0);

  // Panel
  topFiles = $state<FileEntry[] | null>(null);
  extStats = $state<ExtStat[] | null>(null);
  panelLoading = $state(false);

  private infoCache = new Map<string, NodeInfo>();
  private layoutSeq = 0;
  private layoutTimer: ReturnType<typeof setTimeout> | null = null;
  private toastSeq = 0;

  persist() {
    save('theme', this.theme);
    save('colorMode', this.colorMode);
    save('sizeKind', this.sizeKind);
    save('depth', this.depth);
    save('forceWalk', this.forceWalk);
    save('panelOpen', this.panelOpen);
    save('panelTab', this.panelTab);
  }

  async init() {
    try {
      this.api = await backend();
      const [drives, admin] = await Promise.all([this.api.listDrives(), this.api.isAdmin()]);
      this.drives = drives;
      this.admin = admin;
      if (!this.target && drives.length) this.target = drives[0].path;
    } catch (e) {
      this.toast(`No se pudo iniciar: ${errText(e)}`, 'error');
    }
  }

  toast(text: string, kind: 'info' | 'error' = 'info') {
    const id = ++this.toastSeq;
    this.toasts = [...this.toasts, { id, text, kind }];
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), kind === 'error' ? 6000 : 2800);
  }

  // ---------- Escaneo ----------
  async scan(path?: string) {
    if (!this.api || this.scanning) return;
    const p = path ?? this.target;
    if (!p) return;
    this.target = p;
    this.scanning = true;
    this.scanStart = performance.now();
    this.progress = { phase: 'starting', files: 0, dirs: 0, bytes: 0, fraction: -1 };
    this.menu = null;
    try {
      const s = await this.api.startScan(p, { forceWalk: this.forceWalk }, (pr) => (this.progress = pr));
      this.infoCache.clear();
      this.summary = s;
      this.treeVersion++;
      this.selectedId = null;
      this.selectedInfo = null;
      this.hoverIndex = -1;
      this.hoverInfo = null;
      await this.setView(s.root);
    } catch (e) {
      const msg = errText(e);
      if (/cancelad/i.test(msg)) this.toast('Escaneo cancelado');
      else this.toast(`No se pudo escanear: ${msg}`, 'error');
    } finally {
      this.scanning = false;
      this.progress = null;
    }
  }

  async cancel() {
    await this.api?.cancelScan();
  }

  async pickFolder() {
    if (!this.api) return;
    const p = await this.api.pickFolder();
    if (p) await this.scan(p);
  }

  async relaunchAdmin() {
    try {
      await this.api?.relaunchAdmin();
      // En la app real el proceso se cierra; en el simulado se vuelve a consultar
      this.admin = (await this.api?.isAdmin()) ?? this.admin;
    } catch (e) {
      this.toast(`No se pudo reiniciar como administrador: ${errText(e)}`, 'error');
    }
  }

  // ---------- Navegación ----------
  async setView(id: number) {
    if (!this.api) return;
    this.viewRoot = id;
    this.menu = null;
    this.hoverIndex = -1;
    try {
      this.crumbs = await this.api.ancestors(id);
    } catch {
      this.crumbs = [];
    }
  }

  async up() {
    if (this.crumbs.length > 1) await this.setView(this.crumbs[this.crumbs.length - 2].id);
  }

  canUp() {
    return this.crumbs.length > 1;
  }

  // ---------- Layout ----------
  scheduleLayout() {
    if (this.layoutTimer) clearTimeout(this.layoutTimer);
    this.layoutTimer = setTimeout(() => this.fetchLayout(), 60);
  }

  private async fetchLayout() {
    if (!this.api || !this.summary || this.viewRoot < 0 || this.mapW < 4 || this.mapH < 4) return;
    const seq = ++this.layoutSeq;
    const t0 = performance.now();
    this.layoutLoading = true;
    try {
      const buf = await this.api.getLayout({
        root: this.viewRoot,
        width: Math.floor(this.mapW),
        height: Math.floor(this.mapH),
        maxDepth: this.depth,
        sizeKind: this.sizeKind,
        filter: this.filter.trim(),
      });
      if (seq !== this.layoutSeq) return; // llegó otra petición más nueva
      const L = decodeLayout(buf);
      this.layoutMs = performance.now() - t0;
      this.filterError = null;
      this.layout = L;
      this.hoverIndex = -1;
    } catch (e) {
      if (seq !== this.layoutSeq) return;
      const msg = errText(e);
      if (this.filter.trim()) this.filterError = msg;
      else this.toast(msg, 'error');
    } finally {
      if (seq === this.layoutSeq) this.layoutLoading = false;
    }
  }

  // ---------- Info de nodos ----------
  async info(id: number): Promise<NodeInfo | null> {
    if (!this.api) return null;
    const key = `${this.treeVersion}|${id}|${this.sizeKind}|${this.filter.trim()}`;
    const c = this.infoCache.get(key);
    if (c) return c;
    try {
      const inf = await this.api.nodeInfo(id, this.sizeKind, this.filter.trim());
      if (this.infoCache.size > 5000) this.infoCache.clear();
      this.infoCache.set(key, inf);
      return inf;
    } catch {
      return null;
    }
  }

  async setHover(index: number) {
    if (index === this.hoverIndex) return;
    this.hoverIndex = index;
    const L = this.layout;
    if (!L || index < 0) {
      this.hoverInfo = null;
      return;
    }
    const id = L.id[index];
    const inf = await this.info(id);
    if (this.hoverIndex === index) this.hoverInfo = inf;
  }

  async select(id: number | null) {
    this.selectedId = id;
    if (id == null) {
      this.selectedInfo = null;
      this.selectedChain = [];
      return;
    }
    const [inf, chain] = await Promise.all([this.info(id), this.api?.ancestors(id).catch(() => []) ?? []]);
    if (this.selectedId !== id) return;
    this.selectedInfo = inf;
    this.selectedChain = chain.map((c) => c.id);
  }

  /** Índice del rect a resaltar para la selección y si es exacto (o un antecesor visible). */
  selectedRect(): { index: number; exact: boolean } {
    const L = this.layout;
    if (!L || this.selectedId == null) return { index: -1, exact: true };
    const sel = this.selectedId;
    for (let i = 0; i < L.count; i++) if (L.id[i] === sel && L.kind[i] !== KIND_REST) return { index: i, exact: true };
    // No se dibuja: resaltar el antecesor visible más profundo
    const chain = this.selectedChain;
    for (let k = chain.length - 2; k >= 0; k--) {
      for (let i = 0; i < L.count; i++) if (L.id[i] === chain[k]) return { index: i, exact: false };
    }
    return { index: -1, exact: true };
  }

  // ---------- Acciones ----------
  async enter(id: number) {
    const inf = await this.info(id);
    if (inf && inf.isDir) await this.setView(id);
  }

  async open(id: number) {
    try {
      await this.api?.openNode(id);
    } catch (e) {
      this.toast(`No se pudo abrir: ${errText(e)}`, 'error');
    }
  }

  async reveal(id: number) {
    try {
      await this.api?.revealNode(id);
    } catch (e) {
      this.toast(`No se pudo mostrar en el Explorador: ${errText(e)}`, 'error');
    }
  }

  async copyPath(id: number) {
    const inf = await this.info(id);
    if (!inf) return;
    try {
      await navigator.clipboard.writeText(inf.path);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = inf.path;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    this.toast('Ruta copiada');
  }

  async askTrash(id: number) {
    const inf = await this.info(id);
    if (inf) this.confirmTrash = inf;
  }

  async doTrash() {
    const inf = this.confirmTrash;
    if (!inf || !this.api) return;
    this.trashing = true;
    try {
      const r = await this.api.trashNode(inf.id);
      this.toast(`«${inf.name}» enviado a la papelera (${fmtBytes(r.freed)} liberados)`);
      this.infoCache.clear();
      this.treeVersion++;
      if (this.selectedId === inf.id) await this.select(null);
      // Si se borró la vista actual o un antecesor, subir a su padre
      if (this.crumbs.some((c) => c.id === inf.id)) await this.setView(inf.parent >= 0 ? inf.parent : this.summary!.root);
      if (this.summary) {
        this.summary = { ...this.summary, logical: Math.max(0, this.summary.logical - inf.logical), allocated: Math.max(0, this.summary.allocated - inf.allocated) };
      }
      this.scheduleLayout();
    } catch (e) {
      this.toast(`No se pudo enviar a la papelera: ${errText(e)}`, 'error');
    } finally {
      this.trashing = false;
      this.confirmTrash = null;
    }
  }

  async exportView(format: 'csv' | 'json') {
    if (!this.api || this.viewRoot < 0) return;
    try {
      const path = await this.api.pickSavePath(format);
      if (!path) return;
      const r = await this.api.exportTo(this.viewRoot, path, format, this.sizeKind, this.filter.trim());
      this.toast(`Exportadas ${fmtInt(r.rows)} filas a ${path}`);
    } catch (e) {
      this.toast(`Error al exportar: ${errText(e)}`, 'error');
    }
  }

  async loadPanel() {
    if (!this.api || !this.summary || this.viewRoot < 0 || !this.panelOpen) return;
    const root = this.viewRoot;
    const sk = this.sizeKind;
    const f = this.filter.trim();
    this.panelLoading = true;
    try {
      if (this.panelTab === 'top') {
        const r = await this.api.topFiles(root, 100, sk, f);
        if (root === this.viewRoot) this.topFiles = r;
      } else if (this.panelTab === 'ext') {
        const r = await this.api.extStats(root, 60, sk, f);
        if (root === this.viewRoot) this.extStats = r;
      }
    } catch {
      /* el filtro inválido ya se muestra en el campo */
    } finally {
      this.panelLoading = false;
    }
  }

  setDepth(d: number) {
    const nd = Math.max(1, Math.min(12, Math.round(d)));
    if (nd === this.depth) return;
    this.depth = nd;
    this.depthFlash++;
  }
}

export const app = new AppState();

if (import.meta.env.DEV) (window as unknown as Record<string, unknown>).__app = app;
