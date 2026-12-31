<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes, fmtInt, fmtSeconds, fmtSpeed } from '../lib/format.ts';
  import Icon from './Icon.svelte';
  import type { Phase } from '../lib/types.ts';

  const phaseText: Record<Phase, string> = {
    starting: 'Preparando…',
    readingMft: 'Leyendo la MFT',
    walking: 'Recorriendo carpetas',
    building: 'Construyendo el árbol',
    done: 'Listo',
  };

  let now = $state(performance.now());
  $effect(() => {
    const t = setInterval(() => (now = performance.now()), 200);
    return () => clearInterval(t);
  });

  const p = $derived(app.progress);
  const elapsed = $derived(Math.max(0, now - app.scanStart));
  const speed = $derived(p && elapsed > 300 ? (p.bytes / elapsed) * 1000 : 0);
  const det = $derived(!!p && p.fraction >= 0);
  const pct = $derived(det ? Math.round(p!.fraction * 100) : undefined);
</script>

<div class="veil" class:over={!!app.summary}>
  <div class="card" role="status" aria-live="polite" aria-busy="true">
    <div class="head">
      <span class="spin" aria-hidden="true"></span>
      <div>
        <div class="phase">{p ? phaseText[p.phase] : 'Preparando…'}</div>
        <div class="path">{app.target}</div>
      </div>
    </div>
    <div
      class="track"
      class:indet={!det}
      role="progressbar"
      aria-label="Progreso del escaneo"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
    >
      <i style:width={det ? `${(p!.fraction * 100).toFixed(1)}%` : undefined}></i>
    </div>
    <div class="grid num">
      <div><span>Archivos</span><b>{fmtInt(p?.files ?? 0)}</b></div>
      <div><span>Carpetas</span><b>{fmtInt(p?.dirs ?? 0)}</b></div>
      <div><span>Tamaño</span><b>{fmtBytes(p?.bytes ?? 0)}</b></div>
      <div><span>Velocidad</span><b>{speed ? fmtSpeed(speed) : '—'}</b></div>
    </div>
    <div class="foot">
      <span class="dim num">{fmtSeconds(elapsed)}{det ? ` · ${pct} %` : ''}</span>
      <button class="btn" onclick={() => app.cancel()}><Icon name="stop" size={13} /> Cancelar</button>
    </div>
  </div>
</div>

<style>
  .veil {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: var(--bg);
    z-index: 5;
  }
  .veil.over {
    background: color-mix(in srgb, var(--map-bg) 62%, transparent);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }
  .card {
    width: 428px;
    max-width: calc(100% - 32px);
    background: var(--glass-bg-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: var(--shadow);
    padding: 18px 20px 16px;
  }
  .head {
    display: flex;
    gap: 12px;
    align-items: center;
  }
  .phase {
    font-size: 15px;
    font-weight: 600;
  }
  .path {
    color: var(--text-dim);
    font-size: 12px;
    word-break: break-all;
  }
  .spin {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2.5px solid var(--bg-4);
    border-top-color: var(--accent);
    animation: rot 0.8s linear infinite;
    flex-shrink: 0;
  }
  @keyframes rot {
    to {
      transform: rotate(360deg);
    }
  }
  .track {
    height: 7px;
    background: var(--bg-4);
    border-radius: 999px;
    margin: 16px 0 14px;
    overflow: hidden;
    position: relative;
  }
  .track i {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--accent) 0%, color-mix(in srgb, var(--accent) 75%, #2dd4bf) 100%);
    border-radius: 999px;
    transition: width 150ms linear;
  }
  .track.indet i {
    width: 30%;
    position: absolute;
    animation: slide 1.2s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px 16px;
  }
  .grid div {
    display: flex;
    justify-content: space-between;
  }
  .grid span {
    color: var(--text-dim);
  }
  .foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 16px;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
