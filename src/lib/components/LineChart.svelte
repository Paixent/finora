<!--
  Linienverlauf, z. B. voraussichtlicher Kontostand oder Vermögen: eine Hauptlinie,
  optional eine graue Vergleichslinie. Fadenkreuz mit Tooltip bei Maus und
  Pfeiltasten; die Tabelle auf der Seite ist die Textfassung.
-->
<script lang="ts" module>
  export interface ChartPoint {
    /** Beschriftung im Tooltip, z. B. „Ende Januar 2027“ */
    label: string;
    /** Kurze Achsenbeschriftung, z. B. „Jan.“ */
    short: string;
    /** Hauptlinie; `null` am Ende, z. B. für Tage nach heute */
    value: number | null;
    base: number;
  }
</script>

<script lang="ts">
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { formatMoney } from '$lib/ledger.svelte';

  let {
    points,
    compare = false,
    label,
    names = null,
    marker = null,
    hint = null,
    format = formatMoney
  }: {
    points: ChartPoint[];
    /** Vergleichslinie zeigen */
    compare?: boolean;
    /** Name des Diagramms für Screenreader */
    label: string;
    /** Namen der beiden Linien (Legende, Tooltip) */
    names?: { main: string; base: string } | null;
    /** Senkrechte Markierung, z. B. Rentenbeginn */
    marker?: { index: number; label: string } | null;
    /** Bedienhinweis für Screenreader */
    hint?: string | null;
    /** Betrag (Cent) als Text, z. B. ohne Nachkommastellen */
    format?: (cents: number) => string;
  } = $props();

  const mainName = $derived(names?.main ?? t('forecast.series.scenarios'));
  const baseName = $derived(names?.base ?? t('forecast.series.base'));

  const PLOT = 240;
  const AXIS = 30;
  const TOP = 14;
  const LEFT = 72;
  const RIGHT = 96;

  let width = $state(720);
  let active = $state<number | null>(null);

  const plotW = $derived(Math.max(120, width - LEFT - RIGHT));
  const n = $derived(points.length);
  const stepX = $derived(n > 1 ? plotW / (n - 1) : 0);

  /** Glatte Schrittweite in Cent: 1, 2, 2,5 oder 5 mal Zehnerpotenz. */
  function niceStep(raw: number): number {
    const p = 10 ** Math.floor(Math.log10(Math.max(raw, 100)));
    for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= raw) return m * p;
    return 10 * p;
  }

  const domain = $derived.by(() => {
    const values = points.flatMap((p) => [...(p.value === null ? [] : [p.value]), ...(compare ? [p.base] : [])]);
    if (!values.length) values.push(0);
    let lo = Math.min(...values);
    let hi = Math.max(...values);
    // Die Null zeigen, wenn sie ohnehin nah ist
    if (lo > 0 && lo < hi * 0.35) lo = 0;
    if (hi < 0 && hi > lo * 0.35) hi = 0;
    const step = niceStep((hi - lo || Math.abs(hi) || 100_000) / 4);
    lo = Math.floor(lo / step) * step;
    hi = Math.ceil(hi / step) * step;
    if (hi === lo) hi = lo + step;
    const ticks: number[] = [];
    for (let v = lo; v <= hi + step / 2; v += step) ticks.push(v);
    return { lo, hi, ticks };
  });

  const x = (i: number) => LEFT + i * stepX;
  const y = (v: number) => TOP + (1 - (v - domain.lo) / (domain.hi - domain.lo)) * PLOT;

  const axisFormat = $derived(
    new Intl.NumberFormat(i18n.locale, {
      style: 'currency',
      currency: 'EUR',
      maximumFractionDigits: 0,
      notation: Math.max(Math.abs(domain.lo), Math.abs(domain.hi)) >= 1_000_000 ? 'compact' : 'standard'
    })
  );

  const path = (get: (p: ChartPoint) => number | null) =>
    points
      .map((p, i) => [i, get(p)] as const)
      .filter(([, v]) => v !== null)
      .map(([i, v], k) => `${k ? 'L' : 'M'}${x(i).toFixed(1)},${y(v as number).toFixed(1)}`)
      .join(' ');

  // Jede k-te Monatsbeschriftung, damit nichts überlappt
  const every = $derived(Math.max(1, Math.ceil(56 / Math.max(stepX, 1))));
  // Lassen die Punkte selbst Beschriftungen leer, stehen die übrigen alle da
  const given = $derived(points.some((p) => !p.short));
  /** Letzter Punkt mit Wert der Hauptlinie */
  const lastIndex = $derived(points.findLastIndex((p) => p.value !== null));
  const last = $derived(points[lastIndex]);
  const zeroInside = $derived(domain.lo < 0 && domain.hi > 0);
  const baseLabel = $derived(
    compare && n > 0 && (!last || lastIndex < n - 1 || Math.abs(y(points[n - 1].base) - y(last.value ?? 0)) >= 16)
  );
  const show = (v: number | null) => (v === null ? '–' : format(v));

  function pick(e: PointerEvent) {
    const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = ((e.clientX - rect.left) / rect.width) * width;
    active = Math.min(n - 1, Math.max(0, Math.round((px - LEFT) / (stepX || 1))));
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
    const p = points[active ?? n - 1];
    if (!p) return '';
    return compare
      ? `${p.label}: ${show(p.value)} (${mainName}), ${format(p.base)} (${baseName})`
      : `${p.label}: ${show(p.value)}`;
  });

  const tipLeft = $derived(active === null ? 0 : Math.min(Math.max(x(active), 90), width - 90));
</script>

<div class="chart" bind:clientWidth={width}>
  {#if compare}
    <ul class="legend" aria-hidden="true">
      <li><span class="key main"></span>{mainName}</li>
      <li><span class="key base"></span>{baseName}</li>
    </ul>
  {/if}
  <!-- Als Schieberegler bedienbar: Pfeiltasten springen von Monat zu Monat. -->
  <svg
    {width}
    height={TOP + PLOT + AXIS}
    viewBox={`0 0 ${width} ${TOP + PLOT + AXIS}`}
    role="slider"
    aria-label={`${label}. ${hint ?? t('forecast.chart.keys')}`}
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
    {#if zeroInside}
      <rect class="minus" x={LEFT} y={y(0)} width={plotW} height={TOP + PLOT - y(0)} />
    {/if}

    {#each domain.ticks as v}
      <line class="grid" x1={LEFT} x2={LEFT + plotW} y1={y(v)} y2={y(v)} />
      <text class="tick" x={LEFT - 10} y={y(v) + 4} text-anchor="end">{axisFormat.format(v / 100)}</text>
    {/each}

    {#if zeroInside}
      <line class="ref" x1={LEFT} x2={LEFT + plotW} y1={y(0)} y2={y(0)} />
    {/if}

    {#each points as p, i}
      {#if given ? p.short : i % every === 0 || i === n - 1}
        {#if given || i === n - 1 || n - 1 - i >= every}
          <text class="tick" x={x(i)} y={TOP + PLOT + 20} text-anchor={i === 0 ? 'start' : i === n - 1 ? 'end' : 'middle'}>{p.short}</text>
        {/if}
      {/if}
    {/each}

    {#if marker && marker.index > 0 && marker.index < n}
      <line class="mark" x1={x(marker.index)} x2={x(marker.index)} y1={TOP} y2={TOP + PLOT} />
      <text class="mark-label" x={x(marker.index) + 6} y={TOP + 10}>{marker.label}</text>
    {/if}

    {#if active !== null}
      <line class="cross" x1={x(active)} x2={x(active)} y1={TOP} y2={TOP + PLOT} />
    {/if}

    {#if compare}
      <path class="line base" d={path((p) => p.base)} />
    {/if}
    <path class="line main" d={path((p) => p.value)} />

    {#if last && last.value !== null}
      <circle class="dot main" cx={x(lastIndex)} cy={y(last.value)} r="4" />
      <text class="end" x={x(lastIndex) + 10} y={y(last.value) + 4}>{format(last.value)}</text>
    {/if}
    {#if baseLabel}
      <text class="end muted" x={x(n - 1) + 10} y={y(points[n - 1].base) + 4}>{format(points[n - 1].base)}</text>
    {/if}

    {#if active !== null}
      {#if compare}<circle class="dot base" cx={x(active)} cy={y(points[active].base)} r="4" />{/if}
      {#if points[active].value !== null}<circle class="dot main" cx={x(active)} cy={y(points[active].value ?? 0)} r="4" />{/if}
    {/if}
  </svg>

  {#if active !== null}
    {@const p = points[active]}
    <div class="tip" style:left={`${tipLeft}px`} aria-hidden="true">
      <span class="when">{p.label}</span>
      <span class="row"><span class="key main"></span><strong>{show(p.value)}</strong>{#if compare}<span class="muted">{mainName}</span>{/if}</span>
      {#if compare}
        <span class="row"><span class="key base"></span><strong>{format(p.base)}</strong><span class="muted">{baseName}</span></span>
      {/if}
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

  .minus {
    fill: var(--danger-soft);
    opacity: 0.55;
  }

  .ref {
    stroke: var(--ink-2);
    stroke-width: 1.5;
    stroke-dasharray: 6 4;
  }

  .tick {
    fill: var(--ink-3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .cross {
    stroke: var(--line-strong);
    stroke-width: 1;
  }

  .mark {
    stroke: var(--ink-3);
    stroke-width: 1;
    stroke-dasharray: 3 4;
  }

  .mark-label {
    fill: var(--ink-2);
    font-size: 12px;
    font-weight: 560;
  }

  .line {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }

  .line.main {
    stroke: var(--chart-1);
  }

  .line.base {
    stroke: var(--chart-muted);
  }

  .dot {
    stroke: var(--surface);
    stroke-width: 2;
  }

  .dot.main {
    fill: var(--chart-1);
  }

  .dot.base {
    fill: var(--chart-muted);
  }

  .end {
    fill: var(--ink);
    font-size: 13px;
    font-weight: 650;
  }

  .end.muted {
    fill: var(--ink-2);
    font-weight: 500;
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
    width: 16px;
    height: 2px;
    border-radius: 1px;
  }

  .key.main {
    background: var(--chart-1);
  }

  .key.base {
    background: var(--chart-muted);
  }

  .tip {
    position: absolute;
    top: 0;
    display: grid;
    gap: 4px;
    min-width: 150px;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface);
    box-shadow: var(--shadow);
    font-size: var(--text-s);
    transform: translateX(-50%);
    pointer-events: none;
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

  .tip strong {
    font-variant-numeric: tabular-nums;
  }
</style>
