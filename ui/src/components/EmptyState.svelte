<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes } from '../lib/format.ts';
  import Icon from './Icon.svelte';

  const kindName: Record<string, string> = {
    fixed: 'Disco local',
    removable: 'Extraíble',
    network: 'Red',
    cdrom: 'CD/DVD',
    other: 'Unidad',
  };
</script>

<div class="empty">
  <div class="inner">
    <h1>¿Qué quieres analizar?</h1>
    <p>Elige una unidad o una carpeta. Canopy dibuja cada archivo como un rectángulo proporcional a su tamaño.</p>
    <div class="cards">
      {#each app.drives as d (d.path)}
        {@const used = d.total > 0 ? (d.total - d.free) / d.total : 0}
        {@const pct = Math.round(used * 100)}
        <button class="card" onclick={() => app.scan(d.path)} aria-label="Analizar unidad {d.path} ({pct}% usado)">
          <div class="top">
            <span class="letter">{d.path.replace(/\\$/, '')}</span>
            <span class="meta">
              <b>{d.label || kindName[d.kind]}</b>
              <span>{d.fs} · {kindName[d.kind]}</span>
            </span>
            <span class="pct num" class:high={used > 0.9}>{pct}%</span>
          </div>
          <div class="bar" class:full={used > 0.9}><i style:width="{used * 100}%"></i></div>
          <div class="nums num">
            <span>{fmtBytes(d.total - d.free)} usados</span>
            <span>{fmtBytes(d.free)} libres de {fmtBytes(d.total)}</span>
          </div>
        </button>
      {/each}
      <button class="card folder" onclick={() => app.pickFolder()}>
        <span class="fico"><Icon name="folder" size={22} /></span>
        <b>Elegir carpeta…</b>
        <span class="dim">Analizar solo una carpeta</span>
      </button>
    </div>
    {#if !app.drives.length}
      <p class="dim">Buscando unidades…</p>
    {/if}
  </div>
</div>

<style>
  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    overflow: auto;
    background:
      radial-gradient(58% 50% at 15% 10%, var(--accent-bg) 0%, transparent 70%),
      radial-gradient(50% 45% at 88% 85%, color-mix(in srgb, var(--accent) 10%, transparent) 0%, transparent 72%),
      var(--bg);
  }
  .inner {
    width: min(1040px, 100%);
    padding: 28px;
    text-align: center;
  }
  h1 {
    font-size: 24px;
    letter-spacing: -0.025em;
    margin: 0 0 8px;
    font-weight: 700;
  }
  p {
    color: var(--text-dim);
    margin: 0 auto 24px;
    max-width: 56ch;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 14px;
    text-align: left;
  }
  .card {
    text-align: left;
    background: var(--glass-bg);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border);
    box-shadow: var(--glass-highlight), 0 12px 28px -18px rgba(0, 0, 0, 0.35);
    border-radius: 14px;
    padding: 15px 17px;
    display: flex;
    flex-direction: column;
    gap: 11px;
    transition:
      border-color 160ms var(--ease),
      transform 160ms var(--ease),
      background-color 160ms var(--ease);
  }
  .card:hover {
    background: var(--glass-bg-strong);
    border-color: var(--accent);
    transform: translateY(-2px);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .letter {
    font-size: 22px;
    font-weight: 700;
    width: 42px;
    height: 42px;
    border-radius: 10px;
    background: var(--accent-bg);
    color: var(--accent);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .meta {
    display: flex;
    flex-direction: column;
    font-size: 12px;
    color: var(--text-dim);
    min-width: 0;
    flex: 1;
  }
  .meta b {
    font-size: 14px;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pct {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-dim);
    flex-shrink: 0;
  }
  .pct.high {
    color: var(--danger);
  }
  .bar {
    height: 7px;
  }
  .bar.full > i {
    background: var(--danger);
  }
  .nums {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    justify-content: space-between;
    white-space: nowrap;
    font-size: 12px;
    color: var(--text-dim);
  }
  .folder {
    align-items: center;
    justify-content: center;
    border-style: dashed;
    gap: 6px;
    min-height: 112px;
  }
  .fico {
    color: var(--accent);
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
