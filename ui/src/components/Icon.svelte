<script lang="ts">
  // Iconos en línea (trazo 1.6, 16 px)
  let { name, size = 16 }: { name: string; size?: number } = $props();

  const P: Record<string, string> = {
    up: 'M8 13V3M3.5 7.5 8 3l4.5 4.5',
    back: 'M10 3 5 8l5 5',
    chevron: 'M6 4l4 4-4 4',
    down: 'M4 6l4 4 4-4',
    search: 'M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10ZM10.6 10.6 14 14',
    help: 'M6.2 6a1.9 1.9 0 0 1 3.7.6c0 1.3-1.9 1.6-1.9 2.9M8 11.6v.1M8 14.5A6.5 6.5 0 1 0 8 1.5a6.5 6.5 0 0 0 0 13Z',
    view: 'M2 3h12v10H2zM2 7h12M7 7v6',
    panel: 'M2 3h12v10H2zM10 3v10',
    drive: 'M2 9.5h12v3.5H2zM3.2 9.5 4.5 3h7l1.3 6.5M11.5 11.3h.1',
    folder: 'M2 4.5V12.5h12V5.5H7.5L6 4H2z',
    close: 'M4 4l8 8M12 4l-8 8',
    stop: 'M4.5 4.5h7v7h-7z',
    play: 'M5 3.5v9l7-4.5z',
    refresh: 'M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3',
    shield: 'M8 1.8 13 3.6v4c0 3-2.2 5.4-5 6.6-2.8-1.2-5-3.6-5-6.6v-4z',
    open: 'M9 2.5h4.5V7M13.5 2.5 7.5 8.5M12 9.5v4H2.5V4h4',
    reveal: 'M2 4.5V12.5h12V5.5H7.5L6 4H2zM8 8.2l2 1.6-2 1.6',
    copy: 'M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3',
    trash: 'M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 9h5.8l.6-9',
    enter: 'M3 8h8M8 4.5 11.5 8 8 11.5M13.5 2.5v11',
    info: 'M8 14.5A6.5 6.5 0 1 0 8 1.5a6.5 6.5 0 0 0 0 13ZM8 7.3v4M8 4.8v.1',
    list: 'M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.1M2.5 8h.1M2.5 12h.1',
    chart: 'M2.5 13.5h11M4 11V8M7 11V4M10 11V6.5M13 11V9',
    export: 'M8 2v8M4.5 6.5 8 10l3.5-3.5M2.5 11v2.5h11V11',
    sun: 'M8 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM8 1v1.5M8 13.5V15M1 8h1.5M13.5 8H15M3 3l1 1M12 12l1 1M13 3l-1 1M4 12l-1 1',
    moon: 'M13.5 9.8A5.8 5.8 0 0 1 6.2 2.5a5.8 5.8 0 1 0 7.3 7.3Z',
    link: 'M6.5 9.5l3-3M7 4.5l1-1a2.5 2.5 0 0 1 3.5 3.5l-1 1M9 11.5l-1 1A2.5 2.5 0 0 1 4.5 9l1-1',
    warn: 'M8 2 14.5 13.5h-13zM8 6.5v3.2M8 11.6v.1',
  };
</script>

<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={P[name] ?? ''} />
</svg>
