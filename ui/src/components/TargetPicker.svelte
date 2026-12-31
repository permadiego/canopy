<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes } from '../lib/format.ts';
  import { dismiss } from '../lib/actions.ts';
  import Icon from './Icon.svelte';
  import type { Drive } from '../lib/types.ts';

  let open = $state(false);

  const letter = (d: Drive) => d.path.replace(/\\$/, '');
  const cur = $derived(app.drives.find((d) => d.path.toLowerCase() === app.target.toLowerCase()) ?? null);
  const kindName: Record<string, string> = {
    fixed: 'Disco local',
    removable: 'Extraíble',
    network: 'Red',
    cdrom: 'CD/DVD',
    other: 'Unidad',
  };

  function choose(d: Drive) {
    open = false;
    app.scan(d.path);
  }
  function folder() {
    open = false;
    app.pickFolder();
  }
</script>

<div class="wrap">
  <button
    class="target"
    class:open
    onclick={() => (open = !open)}
    disabled={app.scanning}
    title="Unidad o carpeta a analizar"
    aria-haspopup="menu"
    aria-expanded={open}
  >
    <Icon name={cur || !app.target ? 'drive' : 'folder'} />
    {#if cur}
      <span class="main">{letter(cur)}</span>
      <span class="sub num">{fmtBytes(cur.free)} libres<span class="total"> de {fmtBytes(cur.total)}</span></span>
    {:else if app.target}
      <span class="main path" title={app.target}>{app.target}</span>
    {:else}
      <span class="sub">Elegir unidad…</span>
    {/if}
    <Icon name="down" size={12} />
  </button>
  {#if open}
    <div class="pop menu" role="menu" aria-label="Elegir unidad o carpeta" use:dismiss={() => (open = false)}>
      <div class="head">Unidades disponibles</div>
      {#each app.drives as d (d.path)}
        {@const used = d.total > 0 ? (d.total - d.free) / d.total : 0}
        <button role="menuitem" class="drive" class:sel={cur?.path === d.path} onclick={() => choose(d)}>
          <span class="letter">{letter(d)}</span>
          <span class="info">
            <span class="line"><b>{d.label || kindName[d.kind]}</b><span class="dim">{d.fs} · {kindName[d.kind]}</span></span>
            <span class="bar" class:full={used > 0.9}><i style:width="{used * 100}%"></i></span>
            <span class="dim num">{fmtBytes(d.free)} libres de {fmtBytes(d.total)}</span>
          </span>
        </button>
      {/each}
      <div class="sep" role="separator"></div>
      <button role="menuitem" class="item" onclick={folder}><Icon name="folder" /> Elegir carpeta…</button>
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .target {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 8px 0 9px;
    border-radius: var(--radius);
    background: var(--bg-3);
    border: 1px solid var(--border);
    box-shadow: var(--glass-highlight);
    max-width: 300px;
    color: var(--text-dim);
    transition: background-color 150ms var(--ease), border-color 150ms var(--ease), color 150ms var(--ease);
  }
  .target:hover:not(:disabled),
  .target.open {
    background: var(--bg-4);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .target:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .main {
    font-weight: 600;
    color: var(--text);
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    max-width: 210px;
  }
  .sub {
    white-space: nowrap;
    font-size: 12px;
  }
  @media (max-width: 1280px) {
    .total {
      display: none;
    }
  }
  .menu {
    top: 35px;
    left: 0;
    width: 308px;
  }
  .head {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
    padding: 4px 8px 6px;
  }
  .drive {
    display: flex;
    gap: 10px;
    width: 100%;
    text-align: left;
    padding: 8px;
    border-radius: 7px;
    align-items: center;
    transition: background-color 140ms var(--ease);
  }
  .drive:hover {
    background: var(--bg-3);
  }
  .drive.sel {
    background: var(--accent-bg);
  }
  .letter {
    font-size: 16px;
    font-weight: 700;
    width: 32px;
    height: 32px;
    border-radius: 7px;
    background: var(--bg-3);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .info {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .line {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
  .bar.full > i {
    background: var(--danger);
  }
  .sep {
    height: 1px;
    background: var(--border);
    margin: 6px 0;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 8px;
    border-radius: 7px;
    color: var(--text);
    transition: background-color 140ms var(--ease);
  }
  .item:hover {
    background: var(--bg-3);
  }
</style>
