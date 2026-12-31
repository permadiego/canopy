<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes, fmtInt, fmtPct, fmtRelative, fmtRelativeDays } from '../lib/format.ts';
  import { categoryName } from '../lib/categories.ts';
  import { AGE_UNKNOWN, FLAG_HARDLINK, FLAG_UNREADABLE, KIND_DIR, KIND_DIRLEAF, KIND_FILE, KIND_REST } from '../lib/types.ts';

  let { x, y }: { x: number; y: number } = $props();
  let w = $state(0);
  let h = $state(0);

  const d = $derived.by(() => {
    const L = app.layout!;
    const i = app.hoverIndex;
    if (i < 0 || i >= L.count) return null;
    const p = L.parent[i];
    const parentSize = p >= 0 ? L.size[p] : L.rootSize;
    const info = app.hoverInfo && app.hoverInfo.id === L.id[i] ? app.hoverInfo : null;
    return {
      kind: L.kind[i],
      size: L.size[i],
      cnt: L.cnt[i],
      pct: parentSize > 0 ? L.size[i] / parentSize : 0,
      age: L.age[i],
      cat: L.cat[i],
      flags: L.flags[i],
      label: L.labels.get(i) ?? null,
      info,
    };
  });

  const left = $derived(Math.max(6, Math.min(x + 16, window.innerWidth - w - 8)));
  const top = $derived(y + 18 + h > window.innerHeight - 6 ? Math.max(6, y - h - 12) : y + 18);
</script>

{#if d}
  <div class="tip" role="tooltip" style:left="{left}px" style:top="{top}px" bind:clientWidth={w} bind:clientHeight={h}>
    {#if d.kind === KIND_REST}
      <div class="name">{fmtInt(d.cnt)} elementos pequeños</div>
      <div class="sub">en {d.info?.name ?? '…'}</div>
      <div class="grid">
        <span>Tamaño</span><b class="num">{fmtBytes(d.size)}</b>
        <span>Del padre</span><b class="num">{fmtPct(d.pct)}</b>
      </div>
      <div class="hint">Agrupados para no dibujar rectángulos de pocos píxeles. Doble clic para entrar en la carpeta.</div>
    {:else}
      <div class="name">{d.info?.name ?? d.label ?? '…'}</div>
      {#if d.kind === KIND_FILE}
        <div class="sub">{categoryName(d.cat)}{d.info?.ext ? ` · .${d.info.ext}` : ''}</div>
      {:else}
        <div class="sub">Carpeta{d.kind === KIND_DIRLEAF ? ' (cerrada a esta profundidad)' : ''}</div>
      {/if}
      <div class="grid">
        <span>Tamaño</span><b class="num">{fmtBytes(d.size)}</b>
        <span>Del padre</span><b class="num">{fmtPct(d.pct)}</b>
        {#if d.kind !== KIND_FILE}
          <span>Archivos</span><b class="num">{fmtInt(d.cnt)}</b>
        {/if}
        <span>Modificado</span><b>{d.info ? fmtRelative(d.info.mtime) : d.age === AGE_UNKNOWN ? 'desconocido' : fmtRelativeDays(d.age)}</b>
      </div>
      {#if d.flags & FLAG_HARDLINK}
        <div class="note">Hard link: su tamaño se cuenta en otra ruta</div>
      {/if}
      {#if d.flags & FLAG_UNREADABLE}
        <div class="note">Algunas entradas no se pudieron leer</div>
      {/if}
      {#if d.kind === KIND_DIR || d.kind === KIND_DIRLEAF}
        <div class="hint">Doble clic para entrar</div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .tip {
    position: fixed;
    z-index: 60;
    pointer-events: none;
    background: var(--glass-bg-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    box-shadow: var(--shadow);
    padding: 9px 12px 10px;
    max-width: 360px;
    min-width: 196px;
  }
  .name {
    font-weight: 600;
    word-break: break-all;
  }
  .sub {
    color: var(--text-dim);
    font-size: 12px;
    margin-bottom: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 14px;
    font-size: 12px;
  }
  .grid span {
    color: var(--text-dim);
  }
  .grid b {
    font-weight: 500;
    text-align: right;
  }
  .note {
    margin-top: 6px;
    font-size: 12px;
    color: var(--warn-text);
  }
  .hint {
    margin-top: 6px;
    font-size: 11.5px;
    color: var(--text-faint);
  }
</style>
