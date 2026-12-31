<script lang="ts">
  import { app } from '../lib/state.svelte.ts';
</script>

<div class="toasts" aria-live="polite" role="status">
  {#each app.toasts as t (t.id)}
    <div class="toast" class:error={t.kind === 'error'}>{t.text}</div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    bottom: 36px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
    z-index: 95;
    pointer-events: none;
  }
  .toast {
    background: var(--glass-bg-strong);
    backdrop-filter: var(--glass-blur);
    -webkit-backdrop-filter: var(--glass-blur);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow);
    border-radius: 10px;
    padding: 8px 15px;
    max-width: 560px;
    animation: popIn 160ms var(--ease);
  }
  .toast.error {
    border-color: var(--danger);
    color: var(--danger);
  }
</style>
