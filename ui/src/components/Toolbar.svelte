<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import Icon from './Icon.svelte';
  import TargetPicker from './TargetPicker.svelte';
  import Breadcrumb from './Breadcrumb.svelte';
  import FilterBox from './FilterBox.svelte';
  import ViewMenu from './ViewMenu.svelte';
</script>

<header class="toolbar">
  <div class="brand" title="Canopy">
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
      <rect x="1" y="1" width="9" height="16" rx="2.2" fill="#4da3ff" />
      <rect x="11" y="1" width="6" height="9" rx="2.2" fill="#f0a020" />
      <rect x="11" y="11" width="6" height="6" rx="2.2" fill="#3fb950" />
    </svg>
    <span>Canopy</span>
  </div>
  <TargetPicker />
  {#if app.scanning}
    <button
      class="btn danger"
      onclick={() => app.cancel()}
      title="Cancelar el escaneo"
      aria-label="Cancelar el escaneo"
    >
      <Icon name="stop" size={14} /> Cancelar
    </button>
  {:else}
    <button
      class="btn primary"
      onclick={() => app.scan()}
      disabled={!app.target}
      title="Escanear {app.target} (F5)"
    >
      <Icon name={app.summary ? 'refresh' : 'play'} size={14} /> Escanear
    </button>
  {/if}
  <div class="divider" aria-hidden="true"></div>
  <Breadcrumb />
  <FilterBox />
  <ViewMenu />
  <button
    class="icon-btn"
    class:on={app.panelOpen}
    onclick={() => (app.panelOpen = !app.panelOpen)}
    title="Panel lateral (P)"
    aria-label="Alternar panel lateral"
    aria-pressed={app.panelOpen}
  >
    <Icon name="panel" />
  </button>
</header>

<style>
  .toolbar {
    height: 42px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    background: var(--glass-bg);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border-bottom: 1px solid var(--border);
    box-shadow: var(--glass-highlight);
    position: relative;
    z-index: 20;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 700;
    font-size: 14px;
    letter-spacing: -0.015em;
    margin-right: 4px;
  }
  .divider {
    width: 1px;
    height: 20px;
    background: var(--border);
    margin: 0 2px;
  }
  @media (max-width: 1250px) {
    .brand span {
      display: none;
    }
  }
</style>
