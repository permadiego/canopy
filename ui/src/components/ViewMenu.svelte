<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { dismiss } from '../lib/actions.ts';
  import Icon from './Icon.svelte';
  import type { ColorMode } from '../lib/types.ts';

  let open = $state(false);
  const modes: [ColorMode, string, string][] = [
    ['folder', 'Carpeta', 'Un tono por carpeta de primer nivel'],
    ['type', 'Tipo', 'Por categoría de archivo'],
    ['age', 'Antigüedad', 'Por fecha de modificación'],
    ['size', 'Tamaño', 'Por tamaño del archivo'],
  ];
</script>

<div class="wrap">
  <button
    class="btn ghost"
    class:open
    onclick={() => (open = !open)}
    title="Opciones de vista"
    aria-haspopup="dialog"
    aria-expanded={open}
  >
    <Icon name="view" /> Vista <Icon name="down" size={12} />
  </button>
  {#if open}
    <div class="pop menu" role="dialog" aria-label="Opciones de vista" use:dismiss={() => (open = false)}>
      <section>
        <div class="lbl">Colorear por</div>
        <div class="seg full" role="group" aria-label="Modo de color">
          {#each modes as [m, name, tip], i (m)}
            <button
              class:on={app.colorMode === m}
              aria-pressed={app.colorMode === m}
              onclick={() => (app.colorMode = m)}
              title="{tip} (tecla {i + 1})"
            >
              {name}
            </button>
          {/each}
        </div>
      </section>
      <section>
        <div class="lbl">Medida de tamaño</div>
        <div class="seg full" role="group" aria-label="Medida de tamaño">
          <button
            class:on={app.sizeKind === 'logical'}
            aria-pressed={app.sizeKind === 'logical'}
            onclick={() => (app.sizeKind = 'logical')}
            title="Tamaño de los datos"
          >
            Lógico
          </button>
          <button
            class:on={app.sizeKind === 'allocated'}
            aria-pressed={app.sizeKind === 'allocated'}
            onclick={() => (app.sizeKind = 'allocated')}
            title="Espacio ocupado en disco (clústeres)"
          >
            En disco
          </button>
        </div>
      </section>
      <section>
        <div class="lbl row">
          <span>Profundidad del mapa</span><b class="num">{app.depth}</b>
        </div>
        <input
          type="range"
          min="1"
          max="12"
          step="1"
          value={app.depth}
          oninput={(e) => app.setDepth(+(e.target as HTMLInputElement).value)}
          aria-label="Profundidad del mapa"
        />
        <div class="hint">Niveles de carpetas abiertas. También con la rueda del ratón o teclas + / -.</div>
      </section>
      <section>
        <div class="lbl">Tema visual</div>
        <div class="seg full" role="group" aria-label="Tema visual">
          <button class:on={app.theme === 'dark'} aria-pressed={app.theme === 'dark'} onclick={() => (app.theme = 'dark')}>
            <Icon name="moon" size={13} /> Oscuro
          </button>
          <button class:on={app.theme === 'light'} aria-pressed={app.theme === 'light'} onclick={() => (app.theme = 'light')}>
            <Icon name="sun" size={13} /> Claro
          </button>
        </div>
      </section>
      <section>
        <div class="lbl">Escaneo</div>
        <label class="check">
          <input type="checkbox" bind:checked={app.forceWalk} />
          <span>
            Forzar recorrido de carpetas
            <span class="hint">Sin leer la MFT: más lento, útil para comparar o en unidades no NTFS.</span>
          </span>
        </label>
      </section>
      <section class="last">
        <div class="lbl">Atajos de teclado</div>
        <div class="shortcuts">
          <span><span class="kbd">Ctrl</span>+<span class="kbd">F</span> Filtro</span>
          <span><span class="kbd">P</span> Panel</span>
          <span><span class="kbd">Alt</span>+<span class="kbd">↑</span> Subir</span>
          <span><span class="kbd">1</span>–<span class="kbd">4</span> Color</span>
          <span><span class="kbd">Enter</span> Entrar</span>
          <span><span class="kbd">Supr</span> Papelera</span>
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .btn.open {
    background: var(--bg-3);
    border-color: var(--border);
  }
  .menu {
    top: 35px;
    right: 0;
    width: 336px;
    padding: 4px 14px;
  }
  section {
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }
  section.last {
    border-bottom: 0;
  }
  .lbl {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
    margin-bottom: 7px;
  }
  .lbl.row {
    display: flex;
    justify-content: space-between;
  }
  .lbl b {
    color: var(--text);
    font-size: 13px;
  }
  .seg.full {
    display: flex;
  }
  .seg.full button {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 4px;
  }
  input[type='range'] {
    width: 100%;
    accent-color: var(--accent);
  }
  .hint {
    display: block;
    font-size: 11.5px;
    color: var(--text-faint);
    margin-top: 3px;
    line-height: 1.4;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    cursor: pointer;
  }
  .check input {
    margin-top: 2px;
    accent-color: var(--accent);
  }
  .shortcuts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 5px 10px;
    font-size: 11.5px;
    color: var(--text-dim);
  }
</style>
