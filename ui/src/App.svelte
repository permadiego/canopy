<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { app } from './lib/state.svelte.ts';
  import { fmtBytes } from './lib/format.ts';
  import Toolbar from './components/Toolbar.svelte';
  import AdminStrip from './components/AdminStrip.svelte';
  import Treemap from './components/Treemap.svelte';
  import EmptyState from './components/EmptyState.svelte';
  import ScanProgress from './components/ScanProgress.svelte';
  import SidePanel from './components/SidePanel.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import ContextMenu from './components/ContextMenu.svelte';
  import ConfirmModal from './components/ConfirmModal.svelte';
  import Toasts from './components/Toasts.svelte';
  import type { ColorMode } from './lib/types.ts';

  onMount(() => {
    app.init();
  });

  // Tema y ajustes persistentes
  $effect(() => {
    document.documentElement.dataset.theme = app.theme;
  });
  $effect(() => {
    app.theme;
    app.colorMode;
    app.sizeKind;
    app.depth;
    app.forceWalk;
    app.panelOpen;
    app.panelTab;
    untrack(() => app.persist());
  });

  // Nuevo layout cuando cambia algo que lo afecta
  $effect(() => {
    app.summary;
    app.viewRoot;
    app.mapW;
    app.mapH;
    app.depth;
    app.sizeKind;
    app.filter;
    app.treeVersion;
    untrack(() => app.scheduleLayout());
  });

  // Listas del panel
  $effect(() => {
    app.panelOpen;
    app.panelTab;
    app.viewRoot;
    app.sizeKind;
    app.filter;
    app.treeVersion;
    app.summary;
    untrack(() => app.loadPanel());
  });

  // La selección se recalcula con otra medida o filtro
  $effect(() => {
    app.sizeKind;
    app.filter;
    app.treeVersion;
    untrack(() => {
      if (app.selectedId != null) app.select(app.selectedId);
    });
  });

  // Anuncio accesible para lectores de pantalla cuando cambia vista o filtro
  const liveAnnouncement = $derived.by(() => {
    if (!app.summary || !app.layout) return '';
    const cur = app.crumbs.length ? app.crumbs[app.crumbs.length - 1].name : app.summary.path;
    const f = app.filter ? `, filtro ${app.filter}` : '';
    return `Vista ${cur}, ${fmtBytes(app.layout.rootSize)}, profundidad ${app.depth}${f}.`;
  });

  const MODES: ColorMode[] = ['folder', 'type', 'age', 'size'];

  function onkeydown(e: KeyboardEvent) {
    const el = e.target as HTMLElement | null;
    const typing = !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable);

    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      const f = document.getElementById('filter-input') as HTMLInputElement | null;
      f?.focus();
      f?.select();
      return;
    }

    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) {
      if (app.target && !app.scanning && !app.confirmTrash) {
        e.preventDefault();
        app.scan();
      }
      return;
    }

    if (app.confirmTrash) return;

    // Alt + Flecha arriba: subir un nivel (estándar del Explorador de Windows)
    if (e.altKey && e.key === 'ArrowUp' && !typing) {
      e.preventDefault();
      app.up();
      return;
    }

    // Ctrl + C sobre elemento seleccionado (sin texto seleccionado)
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && !typing && app.selectedId != null) {
      const selText = window.getSelection()?.toString() ?? '';
      if (!selText) {
        e.preventDefault();
        app.copyPath(app.selectedId);
      }
      return;
    }

    if (typing || e.ctrlKey || e.altKey || e.metaKey) return;

    switch (e.key) {
      case 'Escape':
        if (app.menu) app.menu = null;
        else if (app.selectedId != null) app.select(null);
        break;
      case 'Backspace':
        e.preventDefault();
        app.up();
        break;
      case 'Enter':
        if (app.selectedInfo?.isDir && el?.tagName !== 'BUTTON') {
          e.preventDefault();
          app.setView(app.selectedInfo.id);
        }
        break;
      case 'Delete':
        if (app.selectedInfo && app.selectedInfo.parent >= 0) {
          e.preventDefault();
          app.askTrash(app.selectedInfo.id);
        }
        break;
      case '1':
      case '2':
      case '3':
      case '4':
        app.colorMode = MODES[+e.key - 1];
        break;
      case 'p':
      case 'P':
        app.panelOpen = !app.panelOpen;
        break;
      case '+':
      case '=':
        app.setDepth(app.depth + 1);
        break;
      case '-':
        app.setDepth(app.depth - 1);
        break;
    }
  }

  // Botón "atrás" del ratón
  function onmouseup(e: MouseEvent) {
    if (e.button === 3) {
      e.preventDefault();
      app.up();
    }
  }
</script>

<svelte:window {onkeydown} {onmouseup} />

<div class="app">
  <Toolbar />
  {#if !app.admin && !app.adminDismissed}
    <AdminStrip />
  {/if}
  <main>
    <div class="map-area">
      {#if app.summary}
        <Treemap />
      {:else if !app.scanning}
        <EmptyState />
      {/if}
      {#if app.scanning}
        <ScanProgress />
      {/if}
    </div>
    {#if app.panelOpen}
      <SidePanel />
    {/if}
  </main>
  <StatusBar />
  <div class="sr-only" role="status" aria-live="polite">{liveAnnouncement}</div>
</div>
<ContextMenu />
<ConfirmModal />
<Toasts />

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  main {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .map-area {
    flex: 1;
    min-width: 0;
    position: relative;
  }
</style>
