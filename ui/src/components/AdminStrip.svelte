<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import Icon from './Icon.svelte';
</script>

<div class="strip" role="status">
  <Icon name="shield" size={14} />
  <span>Sin permisos de administrador: escaneo más lento (recorrido de carpetas).</span>
  <button class="link" onclick={() => app.relaunchAdmin()}>Reiniciar como administrador</button>
  <span class="sp"></span>
  <button class="x" onclick={() => (app.adminDismissed = true)} title="Ocultar aviso" aria-label="Ocultar aviso de permisos">
    <Icon name="close" size={12} />
  </button>
</div>

<style>
  .strip {
    height: 28px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 12px;
    background: var(--warn-bg);
    color: var(--warn-text);
    font-size: 12.5px;
    border-bottom: 1px solid var(--border);
  }
  .link {
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .sp {
    flex: 1;
  }
  .x {
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 5px;
    opacity: 0.85;
    transition: opacity 140ms var(--ease), background-color 140ms var(--ease);
  }
  .x:hover {
    opacity: 1;
    background: rgba(127, 127, 127, 0.22);
  }
</style>
