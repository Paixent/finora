<!--
  Berichte: ein Monat oder ein Jahr im Überblick mit Vergleich zum Zeitraum davor,
  Kategorien, Empfängern und größten Ausgaben. Export als PDF oder Excel.
  Zeitraum in der Adresse: ?monat=2026-12 oder ?jahr=2026.
-->
<script lang="ts">
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { api, chooseSavePath } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { exportContext, periodLabel, shortMonths } from '$lib/export';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { accountName, categoryColor, categoryName, currentMonth, formatDay, formatMoney, isoDate, monthLabel } from '$lib/ledger.svelte';
  import type { ExportFormat, PeriodKind, Report, ReportCategoryLine } from '$lib/types';
  import BarChart, { type BarGroup } from '$lib/components/BarChart.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import LineChart, { type ChartPoint } from '$lib/components/LineChart.svelte';

  const thisMonth = currentMonth();
  const thisYear = thisMonth.slice(0, 4);

  const kind = $derived<PeriodKind>(page.url.searchParams.has('jahr') ? 'year' : 'month');
  const key = $derived.by(() => {
    const p = page.url.searchParams;
    if (kind === 'year') {
      const y = p.get('jahr') ?? '';
      return /^\d{4}$/.test(y) && y <= thisYear ? y : thisYear;
    }
    const m = p.get('monat') ?? '';
    return /^\d{4}-(0[1-9]|1[0-2])$/.test(m) && m <= thisMonth ? m : thisMonth;
  });

  function go(k: PeriodKind, value: string) {
    const q = k === 'year' ? `?jahr=${value}` : value === thisMonth ? '?' : `?monat=${value}`;
    goto(q, { replaceState: true, keepFocus: true, noScroll: true });
  }

  function switchKind(k: PeriodKind) {
    if (k === kind) return;
    if (k === 'year') go('year', key.slice(0, 4));
    else go('month', key === thisYear ? thisMonth : `${key}-12`);
  }

  function shift(d: number): string {
    if (kind === 'year') return String(Number(key) + d);
    const [y, m] = key.split('-').map(Number);
    const date = new Date(y, m - 1 + d, 1);
    return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}`;
  }

  let report = $state<Report | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let showTable = $state(false);
  let ticket = 0;

  async function load(k: PeriodKind, value: string) {
    const mine = ++ticket;
    loading = true;
    try {
      const r = await api.report(k, value);
      if (mine !== ticket) return;
      report = r;
      error = null;
    } catch (e) {
      if (mine === ticket) error = errorText(e);
    } finally {
      if (mine === ticket) loading = false;
    }
  }

  $effect(() => {
    load(kind, key);
  });

  const first = $derived(report?.firstMonth ?? null);
  const canBack = $derived(!!first && (kind === 'year' ? key > first.slice(0, 4) : key > first));
  const canForward = $derived(kind === 'year' ? key < thisYear : key < thisMonth);
  const title = $derived(periodLabel(kind, key));
  const previousTitle = $derived(report ? periodLabel(kind, report.previous.key) : '');
  const totals = $derived(report?.totals ?? null);
  const before = $derived(report?.previousTotals ?? null);
  const compare = $derived(!!before && before.count > 0);
  /** „Vormonat“ oder „Vorjahr“ */
  const beforeName = $derived(kind === 'month' ? t('reports.previous.month') : t('reports.previous.year'));

  // ---------- Diagramm ----------

  const dayFormat = $derived(new Intl.DateTimeFormat(i18n.locale, { day: 'numeric', month: 'long' }));
  const months = $derived(shortMonths(i18n.locale));
  const today = isoDate(new Date());

  /** Monat: Ausgaben aufsummiert, laufender Monat nur bis heute, Vormonat zum Vergleich. */
  const monthPoints = $derived.by<ChartPoint[]>(() => {
    if (!report || kind !== 'month') return [];
    const now = report.series;
    const prev = report.previousSeries;
    const days = Math.max(now.length, prev.length);
    const until = report.period.complete ? null : today;
    let a = 0;
    let b = 0;
    return Array.from({ length: days }, (_, i) => {
      const p = now[i];
      const q = prev[i];
      if (p) a += Math.abs(p.expense);
      if (q) b += Math.abs(q.expense);
      const future = !p || (until !== null && p.key > until);
      return {
        label: p ? dayFormat.format(new Date(`${p.key}T12:00:00`)) : t('reports.chart.day', { day: i + 1 }),
        short: i === 0 || (i + 1) % 5 === 0 ? String(i + 1) : '',
        value: future ? null : a,
        base: b
      };
    });
  });

  const yearGroups = $derived.by<BarGroup[]>(() => {
    if (!report || kind !== 'year') return [];
    return report.series.map((p, i) => ({
      label: monthLabel(p.key),
      short: months[i] ?? p.key,
      a: p.income,
      b: Math.abs(p.expense)
    }));
  });

  const tableRows = $derived.by(() => {
    if (!report) return [];
    let sum = 0;
    const rows = report.series.map((p, i) => {
      sum += Math.abs(p.expense);
      return {
        key: p.key,
        name: kind === 'year' ? monthLabel(p.key) : formatDay(p.key, 'short'),
        income: p.income,
        expense: p.expense,
        net: p.income + p.expense,
        cumulative: sum,
        index: i
      };
    });
    // Im Monat nur Tage mit Buchungen, im Jahr alle Monate
    return kind === 'month' ? rows.filter((r) => r.income || r.expense) : rows;
  });

  const hasChart = $derived(!!report && (report.totals.count > 0 || report.previousTotals.count > 0));

  // ---------- Kategorien ----------

  const wholeFormat = $derived(new Intl.NumberFormat(i18n.locale, { style: 'currency', currency: 'EUR', maximumFractionDigits: 0 }));
  const whole = (cents: number) => wholeFormat.format(Math.round(cents / 100));
  const percent = $derived(new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 1 }));

  function lineName(l: ReportCategoryLine): string {
    return l.categoryId ? categoryName(l.categoryId) : t('reports.uncategorized');
  }

  function lineColor(l: ReportCategoryLine): string {
    return l.categoryId ? categoryColor(l.categoryId) : 'var(--line-strong)';
  }

  const expenseLines = $derived((report?.expenses ?? []).filter((l) => l.amount !== 0));
  const incomeLines = $derived((report?.income ?? []).filter((l) => l.amount !== 0));
  const maxExpense = $derived(Math.max(1, ...expenseLines.map((l) => Math.abs(l.amount))));
  const maxIncome = $derived(Math.max(1, ...incomeLines.map((l) => Math.abs(l.amount))));

  // ---------- Export ----------

  let exporting = $state<ExportFormat | null>(null);
  let saved = $state<{ path: string; name: string } | null>(null);

  async function exportAs(format: ExportFormat) {
    if (!report || exporting) return;
    const r = report;
    let path = await chooseSavePath(
      `${t('reports.file', { period: r.period.key })}.${format}`,
      t(`reports.export.filter.${format}`),
      [format]
    );
    if (!path) return;
    if (!path.toLowerCase().endsWith(`.${format}`)) path += `.${format}`;
    exporting = format;
    saved = null;
    try {
      const context = exportContext(r.period.kind, r.period.key, r.previous.key, r.series.length, format);
      const done = await api.exportReport(r.period.kind, r.period.key, format, path, context);
      saved = { path: done, name: done.split(/[\\/]/).pop() ?? done };
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      exporting = null;
    }
  }

  async function openSaved(reveal: boolean) {
    if (!saved) return;
    try {
      await (reveal ? api.exportReveal(saved.path) : api.exportOpen(saved.path));
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

{#snippet categories(title: string, lines: ReportCategoryLine[], max: number, expense: boolean, total: number)}
  <section class="block">
    <div class="block-head"><h2>{title}</h2><strong class="sum">{formatMoney(total)}</strong></div>
    {#if lines.length}
      <ul class="cats">
        {#each lines as l (l.categoryId ?? '-')}
          {@const amount = Math.abs(l.amount)}
          {@const over = expense && l.budget !== null && amount > l.budget}
          <li>
            <span class="dot" style:background={lineColor(l)}></span>
            <span class="what">
              <strong>{lineName(l)}</strong>
              <span class="muted">
                {percent.format(l.share)} % · {t('reports.category.count', { count: l.count })}{#if l.budget !== null}{' · '}<span class:over>{t('reports.category.budget', { amount: whole(l.budget) })}</span>{/if}
              </span>
            </span>
            <span class="value">
              <strong class:negative={over}>{formatMoney(amount)}</strong>
              {#if compare}<span class="muted">{t('reports.stat.previous', { period: beforeName, value: whole(Math.abs(l.previous)) })}</span>{/if}
            </span>
            <span class="track" aria-hidden="true"><span style:width={`${(amount / max) * 100}%`} style:background={lineColor(l)}></span></span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted few">{t('reports.none')}</p>
    {/if}
  </section>
{/snippet}

<header class="head">
  <div>
    <h1>{t('reports.title')}</h1>
    <p class="muted">{t('reports.lead')}</p>
  </div>
  <div class="segmented" role="tablist" aria-label={t('reports.title')}>
    <button role="tab" aria-selected={kind === 'month'} class:active={kind === 'month'} onclick={() => switchKind('month')}>{t('reports.tab.month')}</button>
    <button role="tab" aria-selected={kind === 'year'} class:active={kind === 'year'} onclick={() => switchKind('year')}>{t('reports.tab.year')}</button>
  </div>
</header>

<div class="bar">
  <div class="period">
    <button class="icon-btn" disabled={!canBack} onclick={() => go(kind, shift(-1))} aria-label={t('reports.prev')} title={t('reports.prev')}>
      <span class="flip"><Icon name="arrow" size={16} /></span>
    </button>
    <h2 aria-live="polite">{title}</h2>
    <button class="icon-btn" disabled={!canForward} onclick={() => go(kind, shift(1))} aria-label={t('reports.next')} title={t('reports.next')}>
      <Icon name="arrow" size={16} />
    </button>
    {#if report && !report.period.complete}<span class="badge">{t('reports.running')}</span>{/if}
  </div>
  <div class="export">
    <span class="muted small">{t('reports.export.label')}</span>
    <button class="btn" disabled={!report || !!exporting} onclick={() => exportAs('pdf')}>
      <Icon name="file" size={16} />{exporting === 'pdf' ? t('reports.export.busy') : 'PDF'}
    </button>
    <button class="btn" disabled={!report || !!exporting} onclick={() => exportAs('xlsx')}>
      <Icon name="download" size={16} />{exporting === 'xlsx' ? t('reports.export.busy') : 'Excel'}
    </button>
  </div>
</div>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if saved}
  <div class="saved" role="status">
    <Icon name="check" size={16} />
    <span>{t('reports.export.saved', { file: saved.name })}</span>
    <button class="link-btn" onclick={() => openSaved(false)}>{t('reports.export.open')}</button>
    <button class="link-btn" onclick={() => openSaved(true)}>{t('reports.export.reveal')}</button>
    <button class="icon-btn small" onclick={() => (saved = null)} aria-label={t('common.close')}><Icon name="x" size={14} /></button>
  </div>
{/if}

{#if report && !report.firstMonth}
  <section class="empty">
    <span class="big-icon"><Icon name="chart" size={26} /></span>
    <h2>{t('reports.empty.title')}</h2>
    <p class="muted">{t('reports.empty.text')}</p>
    <div class="actions">
      <a class="btn primary" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
    </div>
  </section>
{:else if report && totals && before}
  <div class="stats" class:dim={loading}>
    <div class="stat">
      <span class="label">{t('reports.stat.income')}</span>
      <strong>{formatMoney(totals.income)}</strong>
      <span class="muted">{compare ? t('reports.stat.previous', { period: beforeName, value: formatMoney(before.income) }) : t('reports.stat.noPrevious', { period: previousTitle })}</span>
    </div>
    <div class="stat">
      <span class="label">{t('reports.stat.expense')}</span>
      <strong>{formatMoney(Math.abs(totals.expense))}</strong>
      <span class="muted">{compare ? t('reports.stat.previous', { period: beforeName, value: formatMoney(Math.abs(before.expense)) }) : t('reports.stat.noPrevious', { period: previousTitle })}</span>
    </div>
    <div class="stat hero">
      <span class="label">{t('reports.stat.net')}</span>
      <strong class:negative={totals.net < 0}>{formatMoney(totals.net, 'EUR', true)}</strong>
      <span class="muted">{compare ? t('reports.stat.previous', { period: beforeName, value: formatMoney(before.net, 'EUR', true) }) : t('reports.stat.noPrevious', { period: previousTitle })}</span>
    </div>
    <div class="stat">
      <span class="label with-info">{t('reports.stat.rate')}<InfoTip topic={t('reports.stat.rate')} text={t('reports.stat.rate.info')} /></span>
      {#if totals.rate !== null}
        <strong class:negative={totals.rate < 0}>{percent.format(totals.rate)} %</strong>
      {:else}
        <strong class="none">–</strong>
      {/if}
      <span class="muted">
        {#if totals.rate === null}
          {t('reports.stat.rate.none')}
        {:else if compare && before.rate !== null}
          {t('reports.stat.previous', { period: beforeName, value: `${percent.format(before.rate)} %` })}
        {:else}
          {t('reports.stat.rate.sub')}
        {/if}
      </span>
    </div>
  </div>

  {#if report.uncategorized > 0}
    <p class="notice info">
      <Icon name="tag" size={16} />
      <span>{t('reports.uncategorized.note', { count: report.uncategorized })}</span>
      <a href="/umsaetze">{t('reports.uncategorized.link')}</a>
    </p>
  {/if}

  <section class="block" class:dim={loading}>
    <div class="block-head">
      <h2>{kind === 'month' ? t('reports.chart.month') : t('reports.chart.year')}</h2>
    </div>
    {#if !hasChart}
      <p class="muted few">{t('reports.none')}</p>
    {:else if kind === 'month'}
      <LineChart
        points={monthPoints}
        compare
        label={t('reports.chart.month')}
        names={{ main: title, base: previousTitle }}
        hint={t('reports.chart.keys.days')}
        format={whole}
      />
    {:else}
      <BarChart groups={yearGroups} names={{ a: t('reports.stat.income'), b: t('reports.stat.expense') }} label={t('reports.chart.year')} format={whole} />
    {/if}
    {#if hasChart}
      <button class="link-btn table-toggle" aria-expanded={showTable} onclick={() => (showTable = !showTable)}>
        {showTable ? t('reports.table.hide') : t('reports.table.show')}
      </button>
    {/if}
    {#if showTable && hasChart}
      <div class="table-wrap">
        <table class="data">
          <thead>
            <tr>
              <th scope="col">{kind === 'month' ? t('reports.table.day') : t('reports.table.month')}</th>
              <th scope="col" class="num">{t('reports.stat.income')}</th>
              <th scope="col" class="num">{t('reports.stat.expense')}</th>
              <th scope="col" class="num">{kind === 'month' ? t('reports.table.cumulative') : t('reports.stat.net')}</th>
            </tr>
          </thead>
          <tbody>
            {#each tableRows as r (r.key)}
              <tr>
                <th scope="row">{r.name}</th>
                <td class="num">{r.income ? formatMoney(r.income) : '–'}</td>
                <td class="num">{r.expense ? formatMoney(Math.abs(r.expense)) : '–'}</td>
                {#if kind === 'month'}
                  <td class="num strong">{formatMoney(r.cumulative)}</td>
                {:else}
                  <td class="num strong" class:negative={r.net < 0}>{formatMoney(r.net, 'EUR', true)}</td>
                {/if}
              </tr>
            {:else}
              <tr><td colspan="4" class="muted">{t('reports.none')}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <div class="columns" class:dim={loading}>
    {@render categories(t('reports.expenses.title'), expenseLines, maxExpense, true, Math.abs(totals.expense))}
    <div class="stack">
      {@render categories(t('reports.income.title'), incomeLines, maxIncome, false, totals.income)}
      <section class="block facts">
        <div class="block-head"><h2>{t('reports.wealth.title')}</h2></div>
        <dl>
          <div>
            <dt>{t('reports.wealth.saved')}</dt>
            <dd>
              <strong class:negative={report.saved < 0}>{formatMoney(report.saved, 'EUR', report.saved !== 0)}</strong>
              <span class="muted">{t('reports.wealth.saved.sub')}</span>
            </dd>
          </div>
          <div>
            <dt>{report.period.complete ? t('reports.wealth.netWorth') : t('reports.wealth.netWorth.today')}</dt>
            <dd>
              <strong class:none={report.netWorth === null}>{report.netWorth !== null ? formatMoney(report.netWorth) : '–'}</strong>
              <span class="muted">{report.period.complete ? t('reports.wealth.netWorth.sub', { date: formatDay(report.period.to) }) : t('reports.wealth.netWorth.running')}</span>
            </dd>
          </div>
          <div>
            <dt>{kind === 'month' ? t('reports.wealth.change.month') : t('reports.wealth.change.year')}</dt>
            <dd>
              {#if report.netWorthChange !== null}
                <strong class="change" class:up={report.netWorthChange > 0} class:down={report.netWorthChange < 0}>{formatMoney(report.netWorthChange, 'EUR', true)}</strong>
              {:else}
                <strong class="none">–</strong>
              {/if}
              <span class="muted">{t('reports.wealth.change.sub')}</span>
            </dd>
          </div>
        </dl>
      </section>
    </div>
  </div>

  <div class="columns" class:dim={loading}>
    <section class="block">
      <div class="block-head"><h2>{t('reports.payees.title')}</h2></div>
      {#if report.payees.length}
        <ol class="rows">
          {#each report.payees as p, i (p.name)}
            <li>
              <span class="rank">{i + 1}</span>
              <span class="what"><strong>{p.name}</strong><span class="muted">{t('reports.category.count', { count: p.count })}</span></span>
              <span class="amount">{formatMoney(Math.abs(p.amount))}</span>
            </li>
          {/each}
        </ol>
      {:else}
        <p class="muted few">{t('reports.none')}</p>
      {/if}
    </section>
    <section class="block">
      <div class="block-head"><h2>{t('reports.largest.title')}</h2></div>
      {#if report.largest.length}
        <ul class="rows">
          {#each report.largest as tx (tx.id)}
            <li>
              <span class="dot" style:background={tx.categoryId ? categoryColor(tx.categoryId) : 'var(--line-strong)'}></span>
              <span class="what">
                <strong>{tx.counterparty || tx.purpose || '–'}</strong>
                <span class="muted">{formatDay(tx.bookingDate)} · {accountName(tx.accountId)}</span>
              </span>
              <span class="amount">{formatMoney(Math.abs(tx.amount))}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted few">{t('reports.none')}</p>
      {/if}
    </section>
  </div>

  <p class="foot muted"><Icon name="info" size={15} />{t('reports.foot')}</p>
{/if}

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 20px;
  }

  .head p {
    margin-top: 6px;
    max-width: 62ch;
  }

  .segmented {
    display: flex;
    flex: none;
    padding: 3px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }

  .segmented button {
    height: 32px;
    padding: 0 16px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--ink-2);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgb(0 0 0 / 12%);
    font-weight: 600;
  }

  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    margin-bottom: 16px;
  }

  .period {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .period h2 {
    min-width: 9.5em;
    font-size: var(--text-l);
    text-align: center;
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-s);
    background: var(--surface);
    color: var(--ink);
    cursor: pointer;
  }

  .icon-btn:hover:not(:disabled) {
    background: var(--surface-2);
  }

  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .icon-btn.small {
    width: 24px;
    height: 24px;
    margin-left: auto;
    border: 0;
    background: none;
  }

  .flip {
    display: grid;
    transform: scaleX(-1);
  }

  .badge {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .export {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .small {
    font-size: var(--text-xs);
  }

  .saved {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
    padding: 10px 14px;
    border: 1px solid color-mix(in srgb, var(--ok) 35%, var(--line));
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--ok) 8%, var(--surface));
    font-size: var(--text-s);
  }

  .saved > :global(svg) {
    flex: none;
    color: var(--ok);
  }

  .notice.info {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .notice.info a {
    margin-left: auto;
    color: var(--accent);
    font-weight: 560;
  }

  .dim {
    opacity: 0.6;
    transition: opacity 0.15s var(--ease);
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 20px;
  }

  .stat {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .stat .label {
    height: 18px;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-2);
  }

  .stat strong {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }

  .stat.hero {
    border-color: color-mix(in srgb, var(--accent) 30%, var(--line));
  }

  .stat strong.none {
    color: var(--ink-3);
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .negative {
    color: var(--danger);
  }

  .change {
    font-variant-numeric: tabular-nums;
  }

  .change.up {
    color: var(--ok);
  }

  .change.down {
    color: var(--danger);
  }

  .block {
    margin-bottom: 20px;
    padding: 16px 18px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .block-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    margin-bottom: 12px;
  }

  .block-head h2 {
    font-size: var(--text-m);
  }

  .sum {
    font-variant-numeric: tabular-nums;
  }

  .few {
    padding: 18px 0;
    font-size: var(--text-s);
  }

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: var(--text-s);
    font-weight: 560;
    cursor: pointer;
  }

  .table-toggle {
    margin-top: 10px;
  }

  .table-wrap {
    margin-top: 10px;
    max-height: 420px;
    overflow: auto;
  }

  .data {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
  }

  .data th,
  .data td {
    padding: 7px 6px;
    border-top: 1px solid var(--line);
    text-align: left;
    white-space: nowrap;
  }

  .data thead th {
    position: sticky;
    top: 0;
    border-top: 0;
    background: var(--surface);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--ink-2);
  }

  .data tbody th {
    font-weight: 500;
  }

  .num {
    text-align: right !important;
    font-variant-numeric: tabular-nums;
  }

  .strong {
    font-weight: 650;
  }

  .columns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  .cats,
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .cats li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 10px;
    row-gap: 6px;
    padding: 9px 0 10px;
    border-top: 1px solid var(--line);
  }

  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }

  .what {
    display: grid;
    gap: 1px;
    min-width: 0;
  }

  .what strong {
    font-weight: 560;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what .muted,
  .value .muted {
    font-size: var(--text-xs);
  }

  .over {
    color: var(--danger);
    font-weight: 600;
  }

  .value {
    display: grid;
    justify-items: end;
    gap: 1px;
  }

  .value strong {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .track {
    grid-column: 2 / 4;
    height: 4px;
    border-radius: 2px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .track span {
    display: block;
    height: 100%;
    border-radius: 2px;
  }

  .rows li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
  }

  .rank {
    flex: none;
    width: 18px;
    color: var(--ink-3);
    font-size: var(--text-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .rows .what {
    flex: 1;
  }

  .amount {
    flex: none;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .stack {
    display: grid;
    align-content: start;
  }

  .columns {
    align-items: start;
  }

  .facts dl {
    display: grid;
    gap: 0;
    margin: 0;
  }

  .facts dl > div {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
  }

  .facts dt {
    font-weight: 560;
  }

  .facts dd {
    flex: none;
    display: grid;
    justify-items: end;
    gap: 1px;
    margin: 0;
  }

  .facts dd strong {
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .facts dd strong.none {
    color: var(--ink-3);
  }

  .facts .muted {
    font-size: var(--text-xs);
  }

  .empty {
    display: grid;
    justify-items: center;
    gap: 10px;
    margin-bottom: 20px;
    padding: 40px 24px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
    text-align: center;
  }

  .empty p {
    max-width: 58ch;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .big-icon {
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .foot {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 4px;
    font-size: var(--text-s);
  }

  .foot :global(svg) {
    flex: none;
    margin-top: 2px;
  }

  @media (max-width: 960px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .columns {
      grid-template-columns: 1fr;
    }

    .bar {
      flex-wrap: wrap;
    }
  }
</style>
