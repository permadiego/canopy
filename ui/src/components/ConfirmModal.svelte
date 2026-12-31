<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { fmtBytes, fmtInt } from '../lib/format.ts';
  import Icon from './Icon.svelte';

  let cancelBtn = $state<HTMLButtonElement | null>(null);
  let okBtn = $state<HTMLButtonElement | null>(null);
  const c = $derived(app.confirmTrash);

  // Foco inicial seguro en Cancelar para evitar borrados accidentales con Enter
  $effect(() => {
    if (c && cancelBtn) cancelBtn.focus();
  });

  function close() {
    if (!app.trashing) app.confirmTrash = null;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      close();
      return;
    }
    if (e.key === 'Tab' && cancelBtn && okBtn) {
      e.preventDefault();
      if (document.activeElement === cancelBtn) okBtn.focus();
      else cancelBtn.focus();
    }
  }

  function onBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget) close();
  }
</script>

{#if c}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="backdrop" {onkeydown} onclick={onBackdropClick}>
    <div class="modal" role="dialog" aria-modal="true" aria-labelledby="trash-title" aria-describedby="trash-desc">
      <div class="head">
        <span class="ico" aria-hidden="true"><Icon name="trash" size={18} /></span>
        <h2 id="trash-title">¿Enviar a la papelera?</h2>
      </div>
      <div class="what">
        <div class="name">{c.name}</div>
        <div class="path">{c.path}</div>
        <div class="facts num">
          <span><b>{fmtBytes(c.logical)}</b> ({fmtBytes(c.allocated)} en disco)</span>
          {#if c.isDir}<span>{fmtInt(c.files)} archivos · {fmtInt(c.dirs)} carpetas</span>{/if}
        </div>
      </div>
      <p id="trash-desc">Se podrá recuperar desde la Papelera de reciclaje de Windows.</p>
      <div class="actions">
        <button class="btn" bind:this={cancelBtn} onclick={close} disabled={app.trashing}>Cancelar</button>
        <button class="btn danger" bind:this={okBtn} onclick={() => app.doTrash()} disabled={app.trashing}>
          {app.trashing ? 'Enviando…' : 'Enviar a la papelera'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: rgba(6, 12, 20, 0.52);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    display: grid;
    place-items: center;
  }
  .modal {
    width: 446px;
    max-width: calc(100vw - 32px);
    background: var(--glass-bg-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    box-shadow: var(--shadow);
    padding: 18px 20px 16px;
    animation: popIn 160ms var(--ease);
  }
  .head {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .ico {
    color: var(--danger);
    background: var(--danger-bg);
    width: 34px;
    height: 34px;
    border-radius: 9px;
    display: grid;
    place-items: center;
  }
  h2 {
    font-size: 16px;
    margin: 0;
  }
  .what {
    margin: 14px 0 10px;
    background: var(--bg-3);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 10px 12px;
  }
  .name {
    font-weight: 600;
    word-break: break-all;
  }
  .path {
    font-size: 12px;
    color: var(--text-dim);
    word-break: break-all;
    margin-top: 2px;
    user-select: text;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    margin-top: 8px;
    font-size: 12.5px;
  }
  p {
    color: var(--text-dim);
    font-size: 12.5px;
    margin: 0 0 16px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
