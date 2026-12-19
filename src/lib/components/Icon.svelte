<!--
  Strichsymbole, 24er Raster. Einige Pfade stammen aus Lucide (ISC-Lizenz, https://lucide.dev).
-->
<script lang="ts">
  type Shape = { d?: string[]; circles?: [number, number, number][]; rects?: [number, number, number, number, number][] };

  const icons: Record<string, Shape> = {
    lock: { rects: [[3, 11, 18, 11, 2]], d: ['M7 11V7a5 5 0 0 1 10 0v4'] },
    fingerprint: {
      d: [
        'M12 10a2 2 0 0 0-2 2c0 1.02-.1 2.51-.26 4',
        'M14 13.12c0 2.38 0 6.38-1 8.88',
        'M17.29 21.02c.12-.6.43-2.3.5-3.02',
        'M2 12a10 10 0 0 1 18-6',
        'M2 16h.01',
        'M21.8 16c.2-2 .131-5.354 0-6',
        'M5 19.5C5.5 18 6 15 6 12a6 6 0 0 1 .34-2',
        'M8.65 22c.21-.66.45-1.32.57-2',
        'M9 6.8a6 6 0 0 1 9 5.2v2'
      ]
    },
    face: {
      d: [
        'M3 7V5a2 2 0 0 1 2-2h2',
        'M17 3h2a2 2 0 0 1 2 2v2',
        'M21 17v2a2 2 0 0 1-2 2h-2',
        'M7 21H5a2 2 0 0 1-2-2v-2',
        'M8 14s1.5 2 4 2 4-2 4-2',
        'M9 9h.01',
        'M15 9h.01'
      ]
    },
    home: { d: ['M3 10.5 12 3l9 7.5', 'M5 9.5V21h14V9.5', 'M10 21v-6h4v6'] },
    wallet: {
      d: [
        'M19 7V5a2 2 0 0 0-2-2H5a2 2 0 0 0 0 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5',
        'M16 14h.01'
      ]
    },
    list: { d: ['M9 6h12', 'M9 12h12', 'M9 18h12', 'M4 6h.01', 'M4 12h.01', 'M4 18h.01'] },
    sliders: {
      d: ['M4 21v-7', 'M4 10V3', 'M12 21v-9', 'M12 8V3', 'M20 21v-5', 'M20 12V3', 'M1 14h6', 'M9 8h6', 'M17 16h6']
    },
    info: { circles: [[12, 12, 10]], d: ['M12 16v-4', 'M12 8h.01'] },
    download: { d: ['M12 3v12', 'M7 10l5 5 5-5', 'M5 21h14'] },
    copy: {
      rects: [[9, 9, 13, 13, 2]],
      d: ['M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1']
    },
    check: { d: ['M20 6 9 17l-5-5'] },
    shield: { d: ['M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z'] },
    key: { circles: [[7.5, 15.5, 5.5]], d: ['M21 2l-9.6 9.6', 'M15.5 7.5l3 3L22 7l-3-3'] },
    refresh: { d: ['M21 12a9 9 0 1 1-3-6.7L21 8', 'M21 3v5h-5'] },
    x: { d: ['M18 6 6 18', 'M6 6l12 12'] },
    back: { d: ['M19 12H5', 'M12 19l-7-7 7-7'] },
    file: { d: ['M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z', 'M14 3v6h6'] }
  };

  let { name, size = 18 }: { name: string; size?: number } = $props();
  const shape = $derived(icons[name] ?? icons.info);
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.75"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#each shape.rects ?? [] as [x, y, w, h, r]}
    <rect {x} {y} width={w} height={h} rx={r} />
  {/each}
  {#each shape.circles ?? [] as [cx, cy, r]}
    <circle {cx} {cy} {r} />
  {/each}
  {#each shape.d ?? [] as d}
    <path {d} />
  {/each}
</svg>
