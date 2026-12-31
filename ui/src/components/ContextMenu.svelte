<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { dismiss } from '../lib/actions.ts';
  import Icon from './Icon.svelte';

  let menuEl = $state<HTMLDivElement | null>(null);
  let w = $state(224);
  let h = $state(200);
  const m = $derived(app.menu);
  const left = $derived(m ? Math.max(6, Math.min(m.x, window.innerWidth - w - 6)) : 0);
  const top = $derived(m ? Math.max(6, Math.min(m.y, window.innerHeight - h - 6)) : 0);

  $effect(() => {
    if (m && menuEl) {
      const first = menuEl.querySelector<HTMLButtonElement>('button[role="menuitem"]');
      first?.focus();
    }
  });

  function close() {
    app.menu = null;
    app.setHover(-1);
  }

  function run(fn: (id: number) => void) {
    const id = m!.id;
    close();
    fn(id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (!menuEl) return;
    const items = Array.from(menuEl.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]'));
    if (!items.length) return;
    const idx = items.indexOf(document.activeElement as HTMLButtonElement);

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      items[(idx + 1 + items.length) % items.length].focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      items[(idx - 1 + items.length) % items.length].focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      items[items.length - 1].focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }
</script>

{#if m}
  <div
    class="pop ctx"
    bind:this={menuEl}
    style:left="{left}px"
    style:top="{top}px"
    bind:clientWidth={w}
    bind:clientHeight={h}
    use:dismiss={close}
    {onkeydown}
    role="menu"
    tabindex="-1"
    aria-label="Acciones del elemento"
  >
    {#if m.isDir && m.id !== app.viewRoot}
      <button role="menuitem" onclick={() => run((id) => app.setView(id))}><Icon name="enter" /> {m.isRest ? 'Entrar en la carpeta' : 'Entrar'}</button>
    {/if}
    <button role="menuitem" onclick={() => run((id) => app.open(id))}><Icon name="open" /> Abrir</button>
    <button role="menuitem" onclick={() => run((id) => app.reveal(id))}><Icon name="reveal" /> Mostrar en el Explorador</button>
    <button role="menuitem" onclick={() => run((id) => app.copyPath(id))}><Icon name="copy" /> Copiar ruta</button>
    <button role="menuitem" onclick={() => run((id) => { app.select(id); app.panelTab = 'details'; app.panelOpen = true; })}><Icon name="info" /> Detalles</button>
    {#if !m.isRest}
      <div class="sep" role="separator"></div>
      <button role="menuitem" class="danger" onclick={() => run((id) => app.askTrash(id))}><Icon name="trash" /> Enviar a la papelera…</button>
    {/if}
  </div>
{/if}

<style>
  .ctx {
    position: fixed;
    min-width: 224px;
    z-index: 70;
    padding: 5px;
  }
  button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 6px 10px;
    border-radius: 6px;
    text-align: left;
    color: var(--text);
    transition: background-color 130ms var(--ease);
  }
  button :global(svg) {
    color: var(--text-dim);
  }
  button:hover,
  button:focus-visible {
    background: var(--accent-bg);
  }
  .danger,
  .danger :global(svg) {
    color: var(--danger);
  }
  .danger:hover,
  .danger:focus-visible {
    background: var(--danger-bg);
  }
  .sep {
    height: 1px;
    background: var(--border);
    margin: 4px 2px;
  }
</style>
