// Acción: llama a `cb` al pulsar fuera del nodo o con Esc.
export function dismiss(node: HTMLElement, cb: () => void) {
  let fn = cb;
  const down = (e: PointerEvent) => {
    if (!node.contains(e.target as Node)) fn();
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      fn();
    }
  };
  // en el siguiente tick, para no cerrar con el mismo clic que abrió
  const t = setTimeout(() => {
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('keydown', key, true);
  });
  return {
    update(n: () => void) {
      fn = n;
    },
    destroy() {
      clearTimeout(t);
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('keydown', key, true);
    },
  };
}
