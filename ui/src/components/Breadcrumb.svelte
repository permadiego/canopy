<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes } from '../lib/format.ts';
  import Icon from './Icon.svelte';
  import type { Crumb } from '../lib/types.ts';

  const MAX = 6;
  const shown = $derived.by(() => {
    const c = app.crumbs;
    if (c.length <= MAX) return c.map((x) => ({ ...x, gap: false }));
    const out: (Crumb & { gap: boolean })[] = [{ ...c[0], gap: false }, { id: -1, name: '…', gap: true }];
    for (const x of c.slice(c.length - (MAX - 2))) out.push({ ...x, gap: false });
    return out;
  });
  const hidden = $derived(app.crumbs.length > MAX ? app.crumbs.slice(1, app.crumbs.length - (MAX - 2)).map((c) => c.name).join(' › ') : '');
  const label = (c: Crumb) => c.name.replace(/\\$/, '');
</script>

<nav class="crumbs" aria-label="Ruta actual">
  <button
    class="icon-btn"
    onclick={() => app.up()}
    disabled={!app.canUp()}
    title="Subir un nivel (Retroceso o Alt+↑)"
    aria-label="Subir un nivel"
  >
    <Icon name="up" />
  </button>
  {#if app.crumbs.length}
    <div class="path">
      {#each shown as c, i (c.gap ? 'gap' : c.id)}
        {#if i > 0}<span class="sep" aria-hidden="true"><Icon name="chevron" size={11} /></span>{/if}
        {#if c.gap}
          <span class="gap" title={hidden} aria-label="Carpetas intermedias ocultas">…</span>
        {:else}
          {@const isLast = i === shown.length - 1}
          <button
            class="seg"
            class:last={isLast}
            aria-current={isLast ? 'page' : undefined}
            onclick={() => app.setView(c.id)}
            title={label(c)}
          >
            {label(c)}
          </button>
        {/if}
      {/each}
    </div>
    {#if app.layout}
      <span class="size num" title="Tamaño de la vista actual">{fmtBytes(app.layout.rootSize)}</span>
    {/if}
  {:else}
    <span class="empty">Sin escanear</span>
  {/if}
</nav>

<style>
  .crumbs {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    height: 28px;
    padding-right: 4px;
  }
  .path {
    display: flex;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    gap: 1px;
  }
  .seg {
    padding: 3px 7px;
    border-radius: 5px;
    color: var(--text-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 200px;
    min-width: 24px;
    flex-shrink: 1;
    transition: background-color 150ms var(--ease), color 150ms var(--ease);
  }
  .seg:hover {
    background: var(--bg-3);
    color: var(--text);
  }
  .seg.last {
    color: var(--text);
    font-weight: 600;
    flex-shrink: 0;
    max-width: 280px;
  }
  .sep {
    color: var(--text-faint);
    display: inline-flex;
    flex-shrink: 0;
  }
  .gap {
    color: var(--text-faint);
    padding: 0 4px;
  }
  .size {
    color: var(--text-dim);
    background: var(--bg-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 9px;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .empty {
    color: var(--text-faint);
  }
</style>
