<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { app } from '../lib/state.svelte.ts';
  import { Renderer, hitTest, warmText } from '../lib/render.ts';
  import { buildPalette, type Palette } from '../lib/colors.ts';
  import { KIND_DIR, KIND_DIRLEAF, KIND_REST } from '../lib/types.ts';
  import Tooltip from './Tooltip.svelte';

  let box: HTMLDivElement;
  let baseC: HTMLCanvasElement;
  let overC: HTMLCanvasElement;
  let r: Renderer | null = null;
  let pal: Palette | null = null;
  let palTheme = '';
  let mx = $state(0);
  let my = $state(0);
  let inside = $state(false);
  let wheelAcc = 0;

  function palette(): Palette {
    if (!pal || palTheme !== app.theme) {
      document.documentElement.dataset.theme = app.theme;
      pal = buildPalette(app.theme, getComputedStyle(document.documentElement));
      palTheme = app.theme;
    }
    return pal;
  }

  function drawBase() {
    if (!r) return;
    const st = r.draw(app.layout, palette(), app.colorMode);
    app.drawMs = st.ms;
    // Historial para diagnóstico (window.__canopy.draws): ms, rects y tiempos por fase
    const l = r.laps;
    drawLog.push({ ms: +st.ms.toFixed(2), rects: st.rects, w: r.base.width, h: r.base.height, laps: l.slice(1).map((t, j) => +(t - l[j]).toFixed(2)) });
    if (drawLog.length > 30) drawLog.shift();
  }
  const drawLog: { ms: number; rects: number; w: number; h: number; laps: number[] }[] = [];

  function drawOver() {
    if (!r) return;
    const sel = app.selectedRect();
    r.drawOverlay(app.layout, palette(), app.hoverIndex, sel.index, sel.exact);
  }

  onMount(() => {
    r = new Renderer(baseC, overC);
    const ro = new ResizeObserver(() => {
      const w = box.clientWidth;
      const h = box.clientHeight;
      const dpr = window.devicePixelRatio || 1;
      r!.resize(w, h, dpr);
      warmText(dpr);
      app.mapW = w;
      app.mapH = h;
      drawBase();
      drawOver();
    });
    ro.observe(box);
    // Cambios de escala (mover la ventana a otro monitor)
    const mq = () => {
      const m = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      const fn = () => {
        r!.resize(box.clientWidth, box.clientHeight, window.devicePixelRatio || 1);
        drawBase();
        drawOver();
        mq();
      };
      m.addEventListener('change', fn, { once: true });
    };
    mq();
    {
      // Diagnóstico (también en la app real, por CDP): __canopy.bench(n) repinta n veces
      (window as unknown as Record<string, unknown>).__canopy = {
        app,
        draws: drawLog,
        dpr: () => window.devicePixelRatio,
        async bench(n = 20, synthetic = false) {
          const L = synthetic ? (await import('../lib/devbench.ts')).syntheticLayout(r!.cssW, r!.cssH) : app.layout;
          const t: number[] = [];
          const parts: number[] = [];
          for (let k = 0; k < n; k++) {
            t.push(r!.draw(L, palette(), app.colorMode).ms);
            const l = r!.laps;
            for (let j = 1; j < l.length; j++) parts[j - 1] = (parts[j - 1] ?? 0) + (l[j] - l[j - 1]) / n;
          }
          t.sort((a, b) => a - b);
          if (synthetic) drawBase();
          return { rects: L?.count ?? 0, labels: L?.labels.size, median: t[n >> 1], min: t[0], max: t[n - 1], parts: parts.map((p) => +p.toFixed(2)) };
        },
      };
    }
    return () => ro.disconnect();
  });

  // Pintado base: layout, modo de color, tema
  $effect(() => {
    app.layout;
    app.colorMode;
    app.theme;
    untrack(() => {
      drawBase();
      drawOver();
    });
  });

  // Capa: hover y selección
  $effect(() => {
    app.hoverIndex;
    app.selectedId;
    app.selectedChain;
    untrack(drawOver);
  });

  function pos(e: MouseEvent) {
    const b = box.getBoundingClientRect();
    return [e.clientX - b.left, e.clientY - b.top];
  }

  function onmousemove(e: MouseEvent) {
    const [x, y] = pos(e);
    mx = e.clientX;
    my = e.clientY;
    inside = true;
    if (app.menu) return;
    app.setHover(hitTest(app.layout, x, y));
  }

  function onmouseleave() {
    inside = false;
    if (!app.menu) app.setHover(-1);
  }

  function onclick(e: MouseEvent) {
    const [x, y] = pos(e);
    const i = hitTest(app.layout, x, y);
    if (i < 0) {
      app.select(null);
      return;
    }
    app.select(app.layout!.id[i]);
  }

  function ondblclick(e: MouseEvent) {
    const L = app.layout;
    const [x, y] = pos(e);
    const i = hitTest(L, x, y);
    if (!L || i < 0) return;
    const k = L.kind[i];
    if (k === KIND_DIR || k === KIND_DIRLEAF || k === KIND_REST) {
      if (L.id[i] !== app.viewRoot) app.setView(L.id[i]);
    }
  }

  function oncontextmenu(e: MouseEvent) {
    e.preventDefault();
    const L = app.layout;
    const [x, y] = pos(e);
    const i = hitTest(L, x, y);
    if (!L || i < 0) return;
    const k = L.kind[i];
    app.select(L.id[i]);
    app.menu = { x: e.clientX, y: e.clientY, index: i, id: L.id[i], isRest: k === KIND_REST, isDir: k === KIND_DIR || k === KIND_DIRLEAF || k === KIND_REST };
  }

  function onwheel(e: WheelEvent) {
    e.preventDefault();
    wheelAcc += e.deltaY;
    if (Math.abs(wheelAcc) >= 80) {
      app.setDepth(app.depth + (wheelAcc < 0 ? 1 : -1));
      wheelAcc = 0;
    }
  }
</script>

<div
  class="map"
  bind:this={box}
  {onmousemove}
  {onmouseleave}
  {onclick}
  {ondblclick}
  {oncontextmenu}
  {onwheel}
  role="presentation"
>
  <canvas bind:this={baseC}></canvas>
  <canvas bind:this={overC} class="over"></canvas>
  {#if app.layout && app.layout.count === 0 && !app.layoutLoading}
    <div class="nothing">{app.filter ? 'Ningún archivo cumple el filtro en esta carpeta' : 'Carpeta vacía'}</div>
  {/if}
  {#key app.depthFlash}
    {#if app.depthFlash > 0}
      <div class="flash">Profundidad <b>{app.depth}</b></div>
    {/if}
  {/key}
</div>
{#if inside && !app.menu && app.hoverIndex >= 0 && app.layout}
  <Tooltip x={mx} y={my} />
{/if}

<style>
  .map {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: var(--map-bg);
    cursor: default;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .over {
    pointer-events: none;
  }
  .nothing {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-dim);
    pointer-events: none;
  }
  .flash {
    position: absolute;
    left: 50%;
    top: 14px;
    transform: translateX(-50%);
    background: var(--glass-bg-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow);
    border-radius: 999px;
    padding: 4px 14px;
    pointer-events: none;
    animation: fade 1.2s ease forwards;
  }
  @keyframes fade {
    0%,
    60% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }
</style>
