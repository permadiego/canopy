<script lang="ts">
  import { app, type PanelTab } from '../lib/state.svelte.ts';
  import { fmtBytes, fmtDate, fmtInt, fmtPct } from '../lib/format.ts';
  import { CATEGORIES, categoryName } from '../lib/categories.ts';
  import Icon from './Icon.svelte';
  import type { NodeInfo } from '../lib/types.ts';

  const tabs: [PanelTab, string][] = [
    ['details', 'Detalles'],
    ['top', 'Más grandes'],
    ['ext', 'Por extensión'],
  ];

  // Detalles: lo seleccionado o, si no hay, la vista actual
  let viewInfo = $state<NodeInfo | null>(null);
  $effect(() => {
    const id = app.viewRoot;
    app.sizeKind;
    app.filter;
    app.treeVersion;
    if (id < 0) return;
    app.info(id).then((i) => {
      if (app.viewRoot === id) viewInfo = i;
    });
  });
  const d = $derived(app.selectedInfo ?? viewInfo);
  const isSel = $derived(!!app.selectedInfo);

  const topMax = $derived(app.topFiles?.[0]?.size ?? 1);
  const extMax = $derived(app.extStats?.[0]?.size ?? 1);
  const extTotal = $derived((app.extStats ?? []).reduce((a, e) => a + e.size, 0));

  function pickFile(id: number) {
    app.select(id);
  }

  function toggleExtFilter(ext: string) {
    if (!ext) return;
    const token = `*.${ext}`;
    app.filter = app.filter.trim().toLowerCase() === token.toLowerCase() ? '' : token;
  }

  function isExtFiltered(ext: string): boolean {
    if (!ext) return false;
    return app.filter.trim().toLowerCase() === `*.${ext}`.toLowerCase();
  }
</script>

<aside class="panel" aria-label="Panel lateral de detalles y estadísticas">
  <div class="tabs" role="tablist" aria-label="Vistas del panel lateral">
    {#each tabs as [t, name] (t)}
      <button
        id="panel-tab-{t}"
        role="tab"
        aria-selected={app.panelTab === t}
        aria-controls="panel-body"
        class:on={app.panelTab === t}
        onclick={() => (app.panelTab = t)}
      >
        {name}
      </button>
    {/each}
    <button
      class="icon-btn close"
      onclick={() => (app.panelOpen = false)}
      title="Cerrar panel (P)"
      aria-label="Cerrar panel lateral"
    >
      <Icon name="close" size={13} />
    </button>
  </div>

  <div class="body" id="panel-body" role="tabpanel" aria-labelledby="panel-tab-{app.panelTab}">
    {#if !app.summary}
      <p class="hint pad">Escanea una unidad o carpeta para ver aquí los detalles, los archivos más grandes y el reparto por extensión.</p>
    {:else if app.panelTab === 'details'}
      {#if d}
        <div class="details">
          <div class="kind">{isSel ? (d.isDir ? 'Carpeta seleccionada' : 'Archivo seleccionado') : 'Vista actual'}</div>
          <div class="dname">{d.name}</div>
          <div class="dpath">{d.path}</div>

          <div class="size-card">
            <div class="big num">{fmtBytes(d.size)}</div>
            {#if d.parent >= 0 && d.parentSize > 0}
              <div class="ofparent">
                <div class="bar"><i style:width="{Math.min(100, (d.size / d.parentSize) * 100)}%"></i></div>
                <span class="num">{fmtPct(d.size / d.parentSize)} de la carpeta que lo contiene</span>
              </div>
            {/if}
          </div>

          <dl class="num">
            <dt>Lógico</dt><dd>{fmtBytes(d.logical)}</dd>
            <dt>En disco</dt><dd>{fmtBytes(d.allocated)}{#if d.logical > 0 && Math.abs(d.allocated - d.logical) / d.logical > 0.02}<span class="delta"> ({d.allocated > d.logical ? '+' : '−'}{fmtPct(Math.abs(d.allocated - d.logical) / d.logical)})</span>{/if}</dd>
            {#if d.isDir}
              <dt>Archivos</dt><dd>{fmtInt(d.files)}</dd>
              <dt>Carpetas</dt><dd>{fmtInt(d.dirs)}</dd>
            {:else}
              <dt>Tipo</dt><dd>{categoryName(d.category)}{d.ext ? ` (.${d.ext})` : ''}</dd>
            {/if}
            <dt>Modificado</dt><dd>{fmtDate(d.mtime)}</dd>
          </dl>
          {#if app.filter}
            <div class="note info">Tamaños con el filtro «{app.filter}» aplicado.</div>
          {/if}
          {#if d.hardlink}<div class="note">Hard link: su tamaño se cuenta en otra ruta.</div>{/if}
          {#if d.unreadable}<div class="note">Algunas entradas no se pudieron leer.</div>{/if}
          {#if d.reparse}<div class="note">Punto de reanálisis (enlace o unión): su contenido no se cuenta aquí.</div>{/if}

          <div class="actions">
            {#if d.isDir && d.id !== app.viewRoot}
              <button class="btn" onclick={() => app.setView(d.id)}><Icon name="enter" size={14} /> Entrar</button>
            {/if}
            <button class="btn" onclick={() => app.open(d.id)}><Icon name="open" size={14} /> Abrir</button>
            <button class="btn" onclick={() => app.reveal(d.id)}><Icon name="reveal" size={14} /> Mostrar en el Explorador</button>
            <button class="btn" onclick={() => app.copyPath(d.id)}><Icon name="copy" size={14} /> Copiar ruta</button>
            {#if d.parent >= 0}
              <button class="btn trash" onclick={() => app.askTrash(d.id)}><Icon name="trash" size={14} /> Enviar a la papelera…</button>
            {/if}
          </div>
          {#if !isSel}
            <p class="hint">Haz clic en un rectángulo del mapa para ver sus detalles.</p>
          {/if}
        </div>
      {:else}
        <p class="hint pad">Sin datos todavía.</p>
      {/if}
    {:else if app.panelTab === 'top'}
      {#if app.topFiles}
        <ol class="list">
          {#each app.topFiles as f, i (f.id)}
            <li>
              <button
                class="row"
                class:sel={app.selectedId === f.id}
                onclick={() => pickFile(f.id)}
                ondblclick={() => app.reveal(f.id)}
                title="{f.path} (doble clic para mostrar en el Explorador)"
              >
                <span class="rank num">{i + 1}</span>
                <span class="main">
                  <span class="line"><span class="fname">{f.name}</span><span class="fsize num">{fmtBytes(f.size)}</span></span>
                  <span class="fbar"><i style:width="{(f.size / topMax) * 100}%" style:background={CATEGORIES[f.category]?.color}></i></span>
                  <span class="fpath">{f.path.slice(0, f.path.length - f.name.length - 1)}</span>
                </span>
              </button>
            </li>
          {:else}
            <li class="hint pad">No hay archivos en esta vista.</li>
          {/each}
        </ol>
      {:else}
        <p class="hint pad">Cargando…</p>
      {/if}
    {:else}
      {#if app.extStats}
        <p class="ext-tip">Haz clic en una extensión para filtrar el mapa al instante.</p>
        <ol class="list">
          {#each app.extStats as e (e.ext)}
            <li>
              <button
                class="erow"
                class:sel={isExtFiltered(e.ext)}
                disabled={!e.ext}
                onclick={() => toggleExtFilter(e.ext)}
                title={e.ext ? `Filtrar mapa por *.${e.ext}` : 'Archivos sin extensión'}
              >
                <span class="sw" style:background={CATEGORIES[e.category]?.color}></span>
                <span class="main">
                  <span class="line">
                    <span class="fname">{e.ext ? `.${e.ext}` : '(sin extensión)'} <span class="cat">{categoryName(e.category)}</span></span>
                    <span class="fsize num">{fmtBytes(e.size)}</span>
                  </span>
                  <span class="fbar"><i style:width="{(e.size / extMax) * 100}%" style:background={CATEGORIES[e.category]?.color}></i></span>
                  <span class="fpath num">{fmtInt(e.count)} archivos · {fmtPct(extTotal ? e.size / extTotal : 0)}</span>
                </span>
              </button>
            </li>
          {:else}
            <li class="hint pad">No hay archivos en esta vista.</li>
          {/each}
        </ol>
      {:else}
        <p class="hint pad">Cargando…</p>
      {/if}
    {/if}
  </div>

  {#if app.panelTab !== 'details' && app.summary}
    <div class="foot">
      <span class="dim">Exportar la vista</span>
      <button class="btn" onclick={() => app.exportView('csv')}><Icon name="export" size={14} /> CSV</button>
      <button class="btn" onclick={() => app.exportView('json')}><Icon name="export" size={14} /> JSON</button>
    </div>
  {/if}
</aside>

<style>
  .panel {
    width: 324px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--glass-bg);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border-left: 1px solid var(--border);
    min-height: 0;
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .tabs button[role='tab'] {
    padding: 6px 10px 8px;
    color: var(--text-dim);
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    white-space: nowrap;
    transition: color 150ms var(--ease), border-color 150ms var(--ease);
  }
  .tabs button[role='tab']:hover {
    color: var(--text);
  }
  .tabs button.on {
    color: var(--text);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .close {
    margin-left: auto;
    width: 24px;
    height: 24px;
    margin-bottom: 4px;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
  }
  .details {
    padding: 14px 16px;
    user-select: text;
  }
  .kind {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-faint);
  }
  .dname {
    font-size: 15px;
    font-weight: 600;
    word-break: break-all;
    margin-top: 2px;
  }
  .dpath {
    font-size: 12px;
    color: var(--text-dim);
    word-break: break-all;
    margin-top: 2px;
  }
  .size-card {
    margin: 12px 0 4px;
    padding: 10px 12px;
    border-radius: 9px;
    background: var(--bg-3);
    border: 1px solid var(--border);
  }
  .big {
    font-size: 24px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.15;
  }
  .ofparent {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-top: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 16px;
    margin: 12px 0 10px;
    font-size: 12.5px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
    text-align: right;
  }
  .delta {
    color: var(--text-faint);
  }
  .note {
    font-size: 12px;
    color: var(--warn-text);
    background: var(--warn-bg);
    border-radius: 6px;
    padding: 6px 9px;
    margin-bottom: 6px;
  }
  .note.info {
    color: var(--accent);
    background: var(--accent-bg);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 12px;
    user-select: none;
  }
  .actions .btn {
    justify-content: flex-start;
  }
  .actions .trash {
    color: var(--danger);
  }
  .hint {
    color: var(--text-faint);
    font-size: 12px;
  }
  .ext-tip {
    margin: 0;
    padding: 9px 12px 4px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .pad {
    padding: 14px 16px;
    list-style: none;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 4px 0;
  }
  .row,
  .erow {
    display: flex;
    gap: 8px;
    width: 100%;
    text-align: left;
    padding: 7px 12px 7px 8px;
    transition: background-color 140ms var(--ease);
  }
  .erow {
    gap: 9px;
    padding: 7px 12px;
    align-items: flex-start;
  }
  .erow:disabled {
    cursor: default;
  }
  .row:hover,
  .erow:hover:not(:disabled) {
    background: var(--bg-3);
  }
  .row.sel,
  .erow.sel {
    background: var(--accent-bg);
  }
  .rank {
    width: 22px;
    text-align: right;
    color: var(--text-faint);
    font-size: 11px;
    padding-top: 1px;
    flex-shrink: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .line {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .fname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fsize {
    flex-shrink: 0;
    color: var(--text-dim);
    font-size: 12px;
  }
  .fbar {
    height: 4px;
    background: var(--bg-4);
    border-radius: 999px;
    overflow: hidden;
  }
  .fbar i {
    display: block;
    height: 100%;
    border-radius: 999px;
  }
  .fpath {
    font-size: 11.5px;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sw {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    margin-top: 4px;
    flex-shrink: 0;
  }
  .cat {
    color: var(--text-faint);
    font-size: 11.5px;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    border-top: 1px solid var(--border);
  }
  .foot .dim {
    flex: 1;
    color: var(--text-faint);
    font-size: 12px;
  }
</style>
