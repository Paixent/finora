<!--
  Säulen je Zeitraum mit zwei Reihen nebeneinander, z. B. Einnahmen und Ausgaben
  je Monat. Tooltip bei Maus und Pfeiltasten; die Tabelle auf der Seite ist die
  Textfassung.
-->
<script lang="ts" module>
  export interface BarGroup {
    /** Beschriftung im Tooltip, z. B. „Januar 2026“ */
    label: string;
    /** Kurze Achsenbeschriftung, z. B. „Jan.“ */
    short: string;
    /** Erste Reihe (positiv), z. B. Einnahmen */
    a: number;
    /** Zweite Reihe (positiv), z. B. Ausgaben */
    b: number;
  }
</script>

<script lang="ts">
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { formatMoney } from '$lib/ledger.svelte';

  let {
    groups,
    names,
    label,
    format = formatMoney
  }: {
    groups: BarGroup[];
    /** Namen der beiden Reihen (Legende, Tooltip) */
    names: { a: string; b: string };
    /** Name des Diagramms für Screenreader */
    label: string;
    format?: (cents: number) => string;
  } = $props();

  const PLOT = 220;
  const AXIS = 30;
  const TOP = 10;
  const LEFT = 72;
  const RIGHT = 8;
  const GAP = 2;

  let width = $state(720);
  let active = $state<number | null>(null);

  const plotW = $derived(Math.max(120, width - LEFT - RIGHT));
  const n = $derived(groups.length);
  const band = $derived(n ? plotW / n : plotW);
  const bar = $derived(Math.max(3, Math.min(22, (band * 0.62 - GAP) / 2)));

  function niceStep(raw: number): number {
    const p = 10 ** Math.floor(Math.log10(Math.max(raw, 100)));
    for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= raw) return m * p;
    return 10 * p;
  }

  const domain = $derived.by(() => {
    const hi = Math.max(0, ...groups.flatMap((g) => [g.a, g.b]));
    const step = niceStep((hi || 100_000) / 4);
    const top = Math.max(step, Math.ceil(hi / step) * step);
    const ticks: number[] = [];
    for (let v = 0; v <= top + step / 2; v += step) ticks.push(v);
    return { hi: top, ticks };
  });

  const y = (v: number) => TOP + (1 - v / domain.hi) * PLOT;
  const center = (i: number) => LEFT + band * i + band / 2;

  /** Säule mit 4 px Rundung oben, unten gerade auf der Grundlinie. */
  function column(x: number, value: number): string {
    const base = TOP + PLOT;
    const h = Math.max(0, base - y(value));
    if (h < 0.5) return '';
    const r = Math.min(4, bar / 2, h);
    const top = base - h;
    return `M${x},${base}V${top + r}Q${x},${top} ${x + r},${top}H${x + bar - r}Q${x + bar},${top} ${x + bar},${top + r}V${base}Z`;
  }

  const axisFormat = $derived(
    new Intl.NumberFormat(i18n.locale, {
      style: 'currency',
      currency: 'EUR',
      maximumFractionDigits: 0,
      notation: domain.hi >= 1_000_000_00 ? 'compact' : 'standard'
    })
  );

  const every = $derived(Math.max(1, Math.ceil(40 / Math.max(band, 1))));

  function pick(e: PointerEvent) {
    const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = ((e.clientX - rect.left) / rect.width) * width;
    const i = Math.floor((px - LEFT) / band);
    active = i >= 0 && i < n ? i : null;
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault();
      const d = e.key === 'ArrowRight' ? 1 : -1;
      active = Math.min(n - 1, Math.max(0, (active ?? (d > 0 ? -1 : n)) + d));
    } else if (e.key === 'Escape') {
      active = null;
    }
  }

  const valueText = $derived.by(() => {
    const g = groups[active ?? n - 1];
    return g ? `${g.label}: ${format(g.a)} (${names.a}), ${format(g.b)} (${names.b})` : '';
  });

  // Tooltip neben der Säulengruppe, damit er sie nicht verdeckt
  const tipRight = $derived(active !== null && center(active) > width / 2);
  const tipX = $derived(active === null ? 0 : center(active) + (tipRight ? -1 : 1) * (band / 2 + 6));
</script>

<div class="chart" bind:clientWidth={width}>
  <ul class="legend" aria-hidden="true">
    <li><span class="key a"></span>{names.a}</li>
    <li><span class="key b"></span>{names.b}</li>
  </ul>
  <svg
    {width}
    height={TOP + PLOT + AXIS}
    viewBox={`0 0 ${width} ${TOP + PLOT + AXIS}`}
    role="slider"
    aria-label={`${label}. ${t('reports.chart.keys')}`}
    aria-valuemin={0}
    aria-valuemax={n - 1}
    aria-valuenow={active ?? n - 1}
    aria-valuetext={valueText}
    tabindex="0"
    onpointermove={pick}
    onpointerleave={() => (active = null)}
    onkeydown={key}
    onblur={() => (active = null)}
  >
    {#each domain.ticks as v}
      <line class="grid" class:zero={v === 0} x1={LEFT} x2={LEFT + plotW} y1={y(v)} y2={y(v)} />
      <text class="tick" x={LEFT - 10} y={y(v) + 4} text-anchor="end">{axisFormat.format(v / 100)}</text>
    {/each}

    {#if active !== null}
      <rect class="hover" x={LEFT + band * active} y={TOP} width={band} height={PLOT} rx="4" />
    {/if}

    {#each groups as g, i}
      {@const x0 = center(i) - bar - GAP / 2}
      <path class="col a" d={column(x0, g.a)} />
      <path class="col b" d={column(x0 + bar + GAP, g.b)} />
      {#if i % every === 0}
        <text class="tick" x={center(i)} y={TOP + PLOT + 20} text-anchor="middle">{g.short}</text>
      {/if}
    {/each}
  </svg>

  {#if active !== null}
    {@const g = groups[active]}
    <div class="tip" class:left={tipRight} style:left={`${tipX}px`} aria-hidden="true">
      <span class="when">{g.label}</span>
      <span class="row"><span class="key a"></span><span class="muted">{names.a}</span><strong>{format(g.a)}</strong></span>
      <span class="row"><span class="key b"></span><span class="muted">{names.b}</span><strong>{format(g.b)}</strong></span>
      <span class="row net"><span class="muted">{t('reports.net')}</span><strong>{formatMoney(g.a - g.b, 'EUR', true)}</strong></span>
    </div>
  {/if}
</div>

<style>
  .chart {
    position: relative;
    width: 100%;
  }

  svg {
    display: block;
    overflow: visible;
    touch-action: pan-y;
  }

  svg:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 4px;
    border-radius: 4px;
  }

  .grid {
    stroke: var(--line);
    stroke-width: 1;
  }

  .grid.zero {
    stroke: var(--line-strong);
  }

  .tick {
    fill: var(--ink-3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .hover {
    fill: var(--surface-2);
  }

  .col.a {
    fill: var(--chart-1);
  }

  .col.b {
    fill: var(--chart-2);
  }

  .legend {
    display: flex;
    gap: 18px;
    margin: 0 0 10px;
    padding: 0;
    list-style: none;
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .key {
    display: inline-block;
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }

  .key.a {
    background: var(--chart-1);
  }

  .key.b {
    background: var(--chart-2);
  }

  .tip {
    position: absolute;
    top: 40px;
    display: grid;
    gap: 4px;
    min-width: 190px;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface);
    box-shadow: var(--shadow);
    font-size: var(--text-s);
    pointer-events: none;
  }

  .tip.left {
    transform: translateX(-100%);
  }

  .tip .when {
    color: var(--ink-2);
    font-size: var(--text-xs);
  }

  .tip .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .tip .row strong {
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }

  .tip .net {
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
</style>
