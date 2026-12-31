<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes, fmtInt, fmtMs, fmtSeconds } from '../lib/format.ts';
  import { CATEGORIES } from '../lib/categories.ts';
  import { rampCss } from '../lib/colors.ts';
  import { KIND_FILE, KIND_REST } from '../lib/types.ts';

  const s = $derived(app.summary);
  const size = $derived(s ? (app.sizeKind === 'logical' ? s.logical : s.allocated) : 0);

  // Categorías presentes en la vista, por área
  const cats = $derived.by(() => {
    const L = app.layout;
    if (!L || app.colorMode !== 'type') return [];
    const area = new Float64Array(13);
    for (let i = 0; i < L.count; i++) {
      if (L.kind[i] === KIND_FILE && L.cat[i] < 13) area[L.cat[i]] += L.w[i] * L.h[i];
    }
    return CATEGORIES.filter((c) => area[c.id] > 0).sort((a, b) => area[b.id] - area[a.id]);
  });

  const hover = $derived.by(() => {
    const L = app.layout;
    const i = app.hoverIndex;
    if (!L || i < 0 || i >= L.count) return null;
    const inf = app.hoverInfo && app.hoverInfo.id === L.id[i] ? app.hoverInfo : null;
    const rest = L.kind[i] === KIND_REST;
    return {
      path: inf ? (rest ? `${inf.path}\\ · ${fmtInt(L.cnt[i])} elementos pequeños` : inf.path) : (L.labels.get(i) ?? ''),
      size: L.size[i],
    };
  });
  const MAXCHIPS = 7;
</script>

<footer class="status">
  <div class="left num">
    {#if app.scanning}
      <span class="dim">Escaneando…</span>
    {:else if s}
      <span class="mode" class:walk={s.mode === 'walk'} title={s.mode === 'mft' ? 'Lectura directa de la MFT (NTFS)' : 'Recorrido de carpetas'}>
        {s.mode === 'mft' ? 'MFT' : 'Recorrido'}
      </span>
      <span>{fmtInt(s.files)} archivos · {fmtInt(s.dirs)} carpetas · {fmtBytes(size)} · {fmtSeconds(s.elapsedMs)}</span>
      {#if s.errors > 0}<span class="warn" title="Entradas que no se pudieron leer">· {fmtInt(s.errors)} sin acceso</span>{/if}
    {:else}
      <span class="dim">Listo · Ctrl+F filtro · P panel · F5 escanear</span>
    {/if}
  </div>
  <div class="mid">
    {#if hover}
      <span class="path" title={hover.path}>{'‎' + hover.path + '‎'}</span>
      <span class="hsize num">{fmtBytes(hover.size)}</span>
    {/if}
  </div>
  <div class="right">
    {#if app.layout}
      {#if app.colorMode === 'type'}
        <span class="legend">
          {#each cats.slice(0, MAXCHIPS) as c (c.id)}
            <span class="chip"><i style:background={c.color}></i>{c.name}</span>
          {/each}
          {#if cats.length > MAXCHIPS}<span class="dim" title={cats.slice(MAXCHIPS).map((c) => c.name).join(', ')}>+{cats.length - MAXCHIPS}</span>{/if}
        </span>
      {:else if app.colorMode === 'age'}
        <span class="legend"><span class="dim">Hoy</span><i class="ramp" style:background={rampCss('age', app.theme)}></i><span class="dim">10 años</span></span>
      {:else if app.colorMode === 'size'}
        <span class="legend"><span class="dim">4 KB</span><i class="ramp" style:background={rampCss('size', app.theme)}></i><span class="dim">16 GB</span></span>
      {/if}
      <span class="perf num" title="Layout (ida y vuelta) · pintado del mapa · rectángulos">
        {fmtMs(app.layoutMs)} · {fmtMs(app.drawMs)} · {fmtInt(app.layout.count)} rect.
      </span>
    {/if}
  </div>
</footer>

<style>
  .status {
    height: 24px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 10px;
    background: var(--glass-bg);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border-top: 1px solid var(--border);
    font-size: 12px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .left {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .mode {
    font-size: 11px;
    font-weight: 700;
    padding: 0 6px;
    border-radius: 4px;
    background: var(--accent-bg);
    color: var(--accent);
    line-height: 16px;
  }
  .mode.walk {
    background: var(--warn-bg);
    color: var(--warn-text);
  }
  .warn {
    color: var(--warn-text);
  }
  .mid {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 8px;
    justify-content: center;
    color: var(--text);
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
    min-width: 0;
  }
  .hsize {
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .right {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-shrink: 0;
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .chip i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }
  .ramp {
    width: 110px;
    height: 8px;
    border-radius: 999px;
  }
  .perf {
    color: var(--text-faint);
  }
  .dim {
    color: var(--text-faint);
  }
</style>
