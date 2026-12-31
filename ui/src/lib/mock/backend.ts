// Backend simulado para desarrollar en el navegador (no se carga dentro de Tauri).
import type { Backend } from '../api.ts';
import type { Drive, ExtStat, FileEntry, LayoutArgs, NodeInfo, Progress, ScanSummary, SizeKind } from '../types.ts';
import { parseFilter, type Pred } from './filter.ts';
import { computeLayout, DEFAULT_PARAMS, encodeLayout, type Agg } from './layout.ts';
import { buildDriveC, buildGeneric, MockTree } from './tree.ts';

const GB = 1024 ** 3;

const DRIVES: Drive[] = [
  { path: 'C:\\', label: 'Windows', fs: 'NTFS', total: 476.3 * GB, free: 89.9 * GB, kind: 'fixed' },
  { path: 'D:\\', label: 'Datos', fs: 'NTFS', total: 1863 * GB, free: 702 * GB, kind: 'fixed' },
  { path: 'E:\\', label: 'USB', fs: 'exFAT', total: 57.6 * GB, free: 21.3 * GB, kind: 'removable' },
];

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export function createMockBackend(): Backend {
  const params = new URLSearchParams(location.search);
  let admin = !params.has('noadmin');
  const now = Math.floor(Date.now() / 1000);
  let tree: MockTree | null = null;
  let scanMode: 'mft' | 'walk' = 'mft';
  let cancelFlag = false;
  const aggCache = new Map<string, Agg>();
  const predCache = new Map<string, Pred | null>();

  const pred = (filter: string): Pred | null => {
    if (!predCache.has(filter)) predCache.set(filter, parseFilter(filter));
    return predCache.get(filter)!;
  };

  const agg = (sizeKind: SizeKind, filter: string): Agg => {
    const key = `${sizeKind}|${filter}`;
    let a = aggCache.get(key);
    if (a) return a;
    const t = tree!;
    const p = pred(filter);
    const n = t.count;
    a = { size: new Float64Array(n), files: new Uint32Array(n), dirs: new Uint32Array(n) };
    const src = sizeKind === 'logical' ? t.logical : t.alloc;
    for (let i = n - 1; i >= 0; i--) {
      if (t.removed[i]) continue;
      if (!t.isDir[i]) {
        const ok = !p || p({ name: t.name[i], ext: t.ext[i], size: t.logical[i], ageDays: (now - t.mtime[i]) / 86400 });
        if (ok) {
          a.size[i] = src[i];
          a.files[i] = 1;
        }
      }
      const par = t.parent[i];
      if (par >= 0) {
        a.size[par] += a.size[i];
        a.files[par] += a.files[i];
        a.dirs[par] += a.dirs[i] + (t.isDir[i] ? 1 : 0);
      }
    }
    aggCache.set(key, a);
    return a;
  };

  const need = () => {
    if (!tree) throw new Error('No hay ningún escaneo');
    return tree;
  };

  const fileEntry = (t: MockTree, a: Agg, i: number): FileEntry => ({
    id: i, name: t.name[i], path: t.path(i), size: a.size[i], ext: t.ext[i], category: t.cat[i], mtime: t.mtime[i],
  });

  return {
    async listDrives() {
      await sleep(30);
      return DRIVES;
    },
    async isAdmin() {
      return admin;
    },
    async relaunchAdmin() {
      await sleep(300);
      admin = true;
    },
    async startScan(path: string, opts: { forceWalk: boolean }, onProgress: (p: Progress) => void): Promise<ScanSummary> {
      cancelFlag = false;
      const t0 = performance.now();
      const walk = opts.forceWalk || !admin;
      onProgress({ phase: 'starting', files: 0, dirs: 0, bytes: 0, fraction: walk ? -1 : 0 });
      // Construye el árbol "real" antes para que el progreso tenga totales creíbles
      const drive = path.slice(0, 3).toUpperCase();
      let t: MockTree;
      if (drive === 'C:\\') {
        t = buildDriveC(now);
        const sub = t.find(path);
        if (sub > 0) t = subtree(t, sub, path);
      } else {
        t = buildGeneric(path, now, path.length * 7919 + path.charCodeAt(0), drive === 'E:\\' ? 0.08 : 1);
      }
      let totFiles = 0;
      let totDirs = 0;
      let totBytes = 0;
      for (let i = 0; i < t.count; i++) {
        if (t.isDir[i]) totDirs++;
        else {
          totFiles++;
          totBytes += t.logical[i];
        }
      }
      const steps = 20;
      for (let s = 1; s <= steps; s++) {
        await sleep(walk ? 130 : 90);
        if (cancelFlag) throw new Error('escaneo cancelado');
        const f = s / steps;
        onProgress({
          phase: walk ? 'walking' : 'readingMft',
          files: Math.round(totFiles * f), dirs: Math.round(totDirs * f), bytes: totBytes * f,
          fraction: walk ? -1 : f * 0.9,
        });
      }
      onProgress({ phase: 'building', files: totFiles, dirs: totDirs, bytes: totBytes, fraction: walk ? -1 : 0.95 });
      await sleep(200);
      if (cancelFlag) throw new Error('escaneo cancelado');
      tree = t;
      scanMode = walk ? 'walk' : 'mft';
      aggCache.clear();
      const a = agg('logical', '');
      const al = agg('allocated', '');
      onProgress({ phase: 'done', files: totFiles, dirs: totDirs, bytes: totBytes, fraction: 1 });
      return {
        root: 0, path: t.rootPath, mode: scanMode, files: a.files[0], dirs: a.dirs[0],
        logical: a.size[0], allocated: al.size[0], errors: 2, elapsedMs: performance.now() - t0,
      };
    },
    async cancelScan() {
      cancelFlag = true;
    },
    async getLayout(args: LayoutArgs) {
      const t = need();
      const t0 = performance.now();
      const a = agg(args.sizeKind, args.filter);
      // ?area=N baja min_item_area para probar el pintado con muchos rects
      const area = Number(params.get('area')) || DEFAULT_PARAMS.minItemArea;
      const o = computeLayout(t, a, args.root, {
        ...DEFAULT_PARAMS, width: args.width, height: args.height, maxDepth: args.maxDepth, minItemArea: area,
      });
      const us = Math.round((performance.now() - t0) * 1000);
      return encodeLayout(o, a.size[args.root] ?? 0, us);
    },
    async nodeInfo(id: number, sizeKind: SizeKind, filter: string): Promise<NodeInfo> {
      const t = need();
      if (id < 0 || id >= t.count || t.removed[id]) throw new Error('Elemento no encontrado');
      const a = agg(sizeKind, filter);
      const L = agg('logical', filter);
      const A = agg('allocated', filter);
      const par = t.parent[id];
      return {
        id, name: id === 0 ? t.rootPath : t.name[id], path: t.path(id), isDir: t.isDir[id], size: a.size[id],
        logical: L.size[id], allocated: A.size[id], files: a.files[id], dirs: a.dirs[id], mtime: t.mtime[id],
        parent: par, parentSize: par >= 0 ? a.size[par] : a.size[id], ext: t.ext[id], category: t.cat[id],
        hardlink: t.hardlink[id], unreadable: t.unreadable[id], reparse: false,
      };
    },
    async ancestors(id: number) {
      const t = need();
      const chain: { id: number; name: string }[] = [];
      let i = id;
      while (i >= 0) {
        chain.push({ id: i, name: i === 0 ? t.rootPath : t.name[i] });
        i = t.parent[i];
      }
      return chain.reverse();
    },
    async topFiles(root: number, n: number, sizeKind: SizeKind, filter: string) {
      const t = need();
      const a = agg(sizeKind, filter);
      const best: number[] = [];
      for (let i = root; i < t.end[root]; i++) {
        if (t.isDir[i] || t.removed[i] || a.size[i] <= 0) continue;
        if (best.length < n) {
          best.push(i);
          if (best.length === n) best.sort((x, y) => a.size[y] - a.size[x]);
        } else if (a.size[i] > a.size[best[n - 1]]) {
          best[n - 1] = i;
          for (let k = n - 1; k > 0 && a.size[best[k]] > a.size[best[k - 1]]; k--) [best[k], best[k - 1]] = [best[k - 1], best[k]];
        }
      }
      best.sort((x, y) => a.size[y] - a.size[x]);
      return best.map((i) => fileEntry(t, a, i));
    },
    async extStats(root: number, n: number, sizeKind: SizeKind, filter: string): Promise<ExtStat[]> {
      const t = need();
      const a = agg(sizeKind, filter);
      const m = new Map<string, ExtStat>();
      for (let i = root; i < t.end[root]; i++) {
        if (t.isDir[i] || t.removed[i] || a.size[i] <= 0) continue;
        const e = t.ext[i];
        let s = m.get(e);
        if (!s) m.set(e, (s = { ext: e, category: t.cat[i], size: 0, count: 0 }));
        s.size += a.size[i];
        s.count++;
      }
      return [...m.values()].sort((x, y) => y.size - x.size).slice(0, n);
    },
    async openNode(id: number) {
      console.info('[mock] abrir', need().path(id));
    },
    async revealNode(id: number) {
      console.info('[mock] mostrar en el Explorador', need().path(id));
    },
    async trashNode(id: number) {
      const t = need();
      if (id === 0) throw new Error('No se puede enviar la raíz a la papelera');
      const freed = agg('logical', '').size[id];
      for (let i = id; i < t.end[id]; i++) t.removed[i] = true;
      const par = t.parent[id];
      t.children[par] = t.children[par].filter((c) => c !== id);
      aggCache.clear();
      await sleep(150);
      return { freed };
    },
    async exportTo(root: number, path: string, format: 'csv' | 'json', sizeKind: SizeKind, filter: string) {
      const t = need();
      const a = agg(sizeKind, filter);
      let rows = 0;
      for (let i = root; i < t.end[root]; i++) if (!t.removed[i] && a.size[i] > 0) rows++;
      console.info(`[mock] exportar ${rows} filas a ${path} (${format})`);
      await sleep(200);
      return { rows };
    },
    async pickFolder() {
      return window.prompt('Carpeta a analizar (simulado)', 'C:\\Users\\Administrator') || null;
    },
    async pickSavePath(format: 'csv' | 'json') {
      return `C:\\Users\\Administrator\\Documents\\canopy.${format}`;
    },
  };
}

/** Copia el subárbol `sub` como árbol propio (para "Elegir carpeta…" dentro de C:). */
function subtree(src: MockTree, sub: number, path: string): MockTree {
  const t = new MockTree(path.replace(/[\\/]+$/, ''), src.now);
  const map = new Map<number, number>();
  for (let i = sub; i < src.end[sub]; i++) {
    const par = i === sub ? -1 : map.get(src.parent[i])!;
    const id = t.add(i === sub ? '' : src.name[i], src.isDir[i], par, src.logical[i], (src.now - src.mtime[i]) / 86400);
    t.hardlink[id] = src.hardlink[i];
    t.unreadable[id] = src.unreadable[i];
    map.set(i, id);
  }
  for (let i = sub; i < src.end[sub]; i++) t.end[i - sub] = src.end[i] - sub;
  return t;
}
