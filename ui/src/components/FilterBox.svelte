<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
  import { dismiss } from '../lib/actions.ts';
  import Icon from './Icon.svelte';

  let text = $state(app.filter);
  let help = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;

  // Mantiene sincronizado el cuadro si otro componente (ej. Por extensión) cambia app.filter
  $effect(() => {
    const extFilter = app.filter;
    if (timer === null && text !== extFilter) {
      text = extFilter;
    }
  });

  function apply() {
    if (timer) clearTimeout(timer);
    timer = null;
    if (app.filter !== text) app.filter = text;
  }
  function oninput() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(apply, 300);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') apply();
    if (e.key === 'Escape') {
      if (text) {
        text = '';
        apply();
      } else (e.target as HTMLInputElement).blur();
      e.stopPropagation();
    }
  }
  function clear() {
    text = '';
    apply();
  }
  function useExample(ex: string) {
    text = ex;
    apply();
    help = false;
  }
  const examples: [string, string][] = [
    ['*.mp4', 'archivos .mp4 (también .mp4)'],
    ['*.iso *.zip', 'varias extensiones: cualquiera de ellas'],
    ['>500MB', 'mayores de 500 MB (B, KB, MB, GB, TB)'],
    ['<6m', 'modificados hace menos de 6 meses'],
    ['>1y', 'sin tocar desde hace más de 1 año (d, w, m, y)'],
    ['backup', 'nombre que contiene «backup»'],
  ];
</script>

<div class="filter" class:active={!!app.filter} class:bad={!!app.filterError}>
  <span class="ico" aria-hidden="true"><Icon name="search" size={14} /></span>
  <input
    id="filter-input"
    bind:value={text}
    {oninput}
    {onkeydown}
    onblur={apply}
    placeholder="*.mp4  >500MB  <6m"
    spellcheck="false"
    autocomplete="off"
    aria-label="Filtrar archivos"
    aria-invalid={!!app.filterError}
    disabled={!app.summary}
  />
  {#if text}
    <button class="x" onclick={clear} title="Quitar filtro (Esc)" aria-label="Quitar filtro">
      <Icon name="close" size={12} />
    </button>
  {/if}
  <button
    class="q"
    onclick={() => (help = !help)}
    title="Sintaxis del filtro"
    aria-label="Ayuda de sintaxis del filtro"
    aria-expanded={help}
    aria-haspopup="dialog"
  >
    <Icon name="help" size={14} />
  </button>
  {#if app.filterError}
    <div class="err" role="alert">{app.filterError}</div>
  {/if}
  {#if help}
    <div class="pop help" role="dialog" aria-label="Sintaxis del filtro" use:dismiss={() => (help = false)}>
      <div class="title">Filtro de archivos</div>
      <p>Haz clic en cualquier ejemplo para aplicarlo al mapa actual:</p>
      <table>
        <tbody>
          {#each examples as [ex, desc] (ex)}
            <tr>
              <td>
                <button class="ex-btn" disabled={!app.summary} onclick={() => useExample(ex)} title="Aplicar filtro {ex}">
                  <code>{ex}</code>
                </button>
              </td>
              <td>{desc}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <p class="note">
        Separa con espacios, «,» o «;». Tipos distintos se combinan con <b>Y</b> (<code>*.mp4 &gt;1GB</code>); varios del mismo tipo con <b>O</b>. <span class="kbd">Ctrl</span>+<span class="kbd">F</span> para ir aquí.
      </p>
    </div>
  {/if}
</div>

<style>
  .filter {
    position: relative;
    display: flex;
    align-items: center;
    height: 28px;
    width: 230px;
    background: var(--bg-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0 2px 0 8px;
    gap: 4px;
    flex-shrink: 1;
    min-width: 150px;
    transition: border-color 160ms var(--ease), background-color 160ms var(--ease), box-shadow 160ms var(--ease);
  }
  .filter:focus-within {
    border-color: var(--accent);
    background: var(--bg-2);
    box-shadow: 0 0 0 2px var(--accent-bg);
  }
  .filter.active {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent-bg);
  }
  .filter.bad {
    border-color: var(--danger);
    box-shadow: 0 0 0 1px var(--danger);
  }
  .ico {
    color: var(--text-faint);
    display: inline-flex;
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    height: 100%;
    font-family: 'Cascadia Mono', Consolas, monospace;
    font-size: 12px;
    user-select: text;
  }
  input::placeholder {
    color: var(--text-faint);
  }
  .x,
  .q {
    width: 22px;
    height: 22px;
    display: inline-grid;
    place-items: center;
    border-radius: 5px;
    color: var(--text-faint);
    transition: background-color 150ms var(--ease), color 150ms var(--ease);
  }
  .x:hover,
  .q:hover {
    background: var(--bg-4);
    color: var(--text);
  }
  .err {
    position: absolute;
    top: 34px;
    right: 0;
    z-index: 40;
    background: var(--danger);
    color: #fff;
    font-size: 12px;
    padding: 6px 10px;
    border-radius: 7px;
    max-width: 320px;
    box-shadow: var(--shadow);
  }
  .help {
    top: 35px;
    right: 0;
    width: 368px;
    padding: 12px 14px;
    font-size: 12px;
    color: var(--text-dim);
    user-select: text;
  }
  .title {
    color: var(--text);
    font-weight: 600;
    font-size: 13px;
    margin-bottom: 4px;
  }
  p {
    margin: 4px 0 8px;
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td {
    padding: 3px 0;
    vertical-align: middle;
  }
  td:first-child {
    width: 104px;
  }
  .ex-btn {
    border-radius: 4px;
    transition: transform 120ms var(--ease);
  }
  .ex-btn:hover:not(:disabled) code {
    border-color: var(--accent);
    color: var(--accent);
  }
  .ex-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  code {
    font-family: 'Cascadia Mono', Consolas, monospace;
    color: var(--text);
    background: var(--bg-3);
    border: 1px solid var(--border);
    padding: 1px 6px;
    border-radius: 4px;
    transition: border-color 140ms var(--ease), color 140ms var(--ease);
  }
  .note {
    margin-top: 10px;
    line-height: 1.55;
  }
</style>
