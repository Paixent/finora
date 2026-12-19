<!--
  Prognose: voraussichtlicher Kontostand für die nächsten Monate aus Verträgen,
  Raten und dem Durchschnitt der letzten Monate, dazu „Was wäre wenn“.
-->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { currentMonth, formatMoney, ledger, monthLabel } from '$lib/ledger.svelte';
  import { newScenario, planning, toScenario } from '$lib/planning.svelte';
  import type { Forecast, Scenario } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import ForecastChart, { type ChartPoint } from '$lib/components/planning/ForecastChart.svelte';

  const ranges = [3, 6, 12, 24];
  const durations = ['1', '3', '6', '12', '24', 'forever'];
  const startMonths = Array.from({ length: 24 }, (_, i) => currentMonth(i));

  let data = $state<Forecast | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  const scenarios = $derived(planning.scenarios.map(toScenario).filter((s): s is Scenario => s !== null));
  const hasScenarios = $derived(scenarios.length > 0);

  // Beim Tippen in „Was wäre wenn“ kurz warten, beim ersten Laden nicht.
  let timer: ReturnType<typeof setTimeout>;
  let first = true;
  $effect(() => {
    const months = planning.months;
    const list = $state.snapshot(scenarios);
    clearTimeout(timer);
    timer = setTimeout(() => load(months, list), first ? 0 : 250);
    first = false;
    return () => clearTimeout(timer);
  });

  async function load(months: number, list: Scenario[]) {
    loading = true;
    try {
      data = await api.forecast(months, list);
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  const shortMonth = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short' }));
  const shortMonthYear = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short', year: '2-digit' }));
  const tableFormat = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short', year: 'numeric' }));
  const tableMonth = (m: string) => tableFormat.format(monthDate(m));
  const monthDate = (m: string) => new Date(Number(m.slice(0, 4)), Number(m.slice(5, 7)) - 1, 1);

  const points = $derived.by<ChartPoint[]>(() => {
    if (!data) return [];
    const start: ChartPoint = {
      label: t('common.today'),
      short: t('common.today'),
      value: data.basis.balance,
      base: data.basis.balance
    };
    return [
      start,
      ...data.months.map((m) => {
        const d = monthDate(m.month);
        return {
          label: t('forecast.endOf', { month: monthLabel(m.month) }),
          short: d.getMonth() === 0 ? shortMonthYear.format(d) : shortMonth.format(d),
          value: m.balance,
          base: m.baseBalance
        };
      })
    ];
  });

  const last = $derived(data?.months.at(-1) ?? null);
  const lowest = $derived(data?.months.length ? data.months.reduce((a, b) => (b.balance < a.balance ? b : a)) : null);
  const firstNegative = $derived(data?.months.find((m) => m.balance < 0) ?? null);
  const perMonth = $derived(
    data ? data.basis.fixedIncome + data.basis.fixedExpense + data.basis.plans + data.basis.variableIncome + data.basis.variableExpense : 0
  );
  const impact = $derived(last ? last.balance - last.baseBalance : 0);

  function addScenario() {
    planning.scenarios.push(newScenario());
  }

  function removeScenario(id: number) {
    planning.scenarios = planning.scenarios.filter((s) => s.id !== id);
  }

  function durationName(d: string) {
    if (d === 'forever') return t('forecast.scenarios.forever');
    if (d === '1') return t('forecast.scenarios.once');
    return t('forecast.scenarios.months', { count: Number(d) });
  }
</script>

<header class="head">
  <div>
    <h1>{t('forecast.title')}</h1>
    <p class="muted">{t('forecast.lead')}</p>
  </div>
</header>

{#if !ledger.accounts.length}
  <section class="empty">
    <span class="big-icon"><Icon name="trend" size={26} /></span>
    <h2>{t('forecast.empty.title')}</h2>
    <p class="muted">{t('forecast.empty.text')}</p>
    <div class="actions">
      <a class="btn primary" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
      <a class="btn" href="/vertraege?neu=vertrag"><Icon name="plus" size={16} />{t('contracts.add')}</a>
    </div>
  </section>
{:else}
  <div class="filters">
    <span id="range-label" class="muted">{t('forecast.range')}</span>
    <div class="segmented" role="radiogroup" aria-labelledby="range-label">
      {#each ranges as r}
        <button type="button" role="radio" aria-checked={planning.months === r} class:active={planning.months === r} onclick={() => (planning.months = r)}>
          {t('forecast.months', { count: r })}
        </button>
      {/each}
    </div>
  </div>

  {#if error}<p class="notice error" role="alert">{error}</p>{/if}

  {#if data && last && lowest}
    <div class="stats" class:stale={loading}>
      <div class="stat">
        <span class="label">{t('common.today')}</span>
        <strong>{formatMoney(data.basis.balance)}</strong>
        <span class="muted">{t('forecast.stat.today.sub')}</span>
      </div>
      <div class="stat">
        <span class="label">{t('forecast.stat.end', { month: monthLabel(last.month) })}</span>
        <strong class:neg={last.balance < 0}>{formatMoney(last.balance)}</strong>
        <span class="muted">{t('forecast.stat.change', { amount: formatMoney(last.balance - data.basis.balance, 'EUR', true) })}</span>
      </div>
      <div class="stat">
        <span class="label">{t('forecast.stat.lowest')}</span>
        <strong class:neg={lowest.balance < 0}>{formatMoney(lowest.balance)}</strong>
        <span class="muted">{t('forecast.endOf', { month: monthLabel(lowest.month) })}</span>
      </div>
      <div class="stat">
        <span class="label with-info">{t('forecast.stat.perMonth')}<InfoTip topic={t('forecast.stat.perMonth')} text={t('forecast.stat.perMonth.info')} /></span>
        <strong class:neg={perMonth < 0}>{formatMoney(perMonth, 'EUR', true)}</strong>
        <span class="muted">{t('forecast.stat.perMonth.sub')}</span>
      </div>
    </div>

    {#if firstNegative}
      <p class="notice warn" role="status">
        <Icon name="alert" size={16} />
        {t('forecast.warning.negative', { month: monthLabel(firstNegative.month), amount: formatMoney(firstNegative.balance) })}
      </p>
    {/if}

    <section class="block" class:stale={loading} aria-labelledby="chart-title">
      <div class="block-head">
        <h2 id="chart-title">{t('forecast.chart.title')}</h2>
        <span class="muted">{t('forecast.chart.sub')}</span>
      </div>
      <ForecastChart {points} compare={hasScenarios} label={t('forecast.chart.title')} />
    </section>

    <section class="block" aria-labelledby="scenarios-title">
      <div class="block-head">
        <h2 id="scenarios-title" class="with-info">
          {t('forecast.scenarios.title')}
          <InfoTip topic={t('forecast.scenarios.title')} text={t('forecast.scenarios.info')} />
        </h2>
        {#if hasScenarios}
          <span class="muted">
            {t('forecast.scenarios.effect', { month: monthLabel(last.month), amount: formatMoney(impact, 'EUR', true) })}
          </span>
        {/if}
      </div>
      {#if planning.scenarios.length}
        <ul class="scenarios">
          {#each planning.scenarios as s, i (s.id)}
            <li>
              <label class="field grow">
                <span>{t('forecast.scenarios.label')}</span>
                <input type="text" maxlength="80" bind:value={s.label} placeholder={t('forecast.scenarios.label.placeholder')} />
              </label>
              <div class="field">
                <span id={`dir-${s.id}`}>{t('forecast.scenarios.kind')}</span>
                <div class="segmented" role="radiogroup" aria-labelledby={`dir-${s.id}`}>
                  <button type="button" role="radio" aria-checked={s.direction === 'out'} class:active={s.direction === 'out'} onclick={() => (s.direction = 'out')}>
                    {t('forecast.scenarios.out')}
                  </button>
                  <button type="button" role="radio" aria-checked={s.direction === 'in'} class:active={s.direction === 'in'} onclick={() => (s.direction = 'in')}>
                    {t('forecast.scenarios.in')}
                  </button>
                </div>
              </div>
              <label class="field">
                <span>{t('forecast.scenarios.amount')}</span>
                <input type="text" inputmode="decimal" bind:value={s.amountText} placeholder="0,00" />
              </label>
              <label class="field">
                <span>{t('forecast.scenarios.start')}</span>
                <select bind:value={s.start}>
                  {#each startMonths as m}<option value={m}>{monthLabel(m)}</option>{/each}
                </select>
              </label>
              <label class="field">
                <span>{t('forecast.scenarios.duration')}</span>
                <select bind:value={s.duration}>
                  {#each durations as d}<option value={d}>{durationName(d)}</option>{/each}
                </select>
              </label>
              <button class="icon-btn remove" aria-label={t('forecast.scenarios.remove', { n: i + 1 })} onclick={() => removeScenario(s.id)}>
                <Icon name="x" size={16} />
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">{t('forecast.scenarios.empty')}</p>
      {/if}
      <button class="btn add" onclick={addScenario}><Icon name="plus" size={16} />{t('forecast.scenarios.add')}</button>
    </section>

    <section class="block" class:stale={loading} aria-labelledby="table-title">
      <div class="block-head">
        <h2 id="table-title">{t('forecast.table.title')}</h2>
      </div>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th scope="col">{t('forecast.table.month')}</th>
              <th scope="col">{t('forecast.table.income')}</th>
              <th scope="col">{t('forecast.table.fixed')}</th>
              <th scope="col">{t('forecast.table.variable')}</th>
              {#if hasScenarios}<th scope="col">{t('forecast.scenarios.title')}</th>{/if}
              <th scope="col">{t('forecast.table.net')}</th>
              <th scope="col">{t('forecast.table.balance')}</th>
            </tr>
          </thead>
          <tbody>
            {#each data.months as m, i (m.month)}
              <tr>
                <th scope="row">{i === 0 ? t('forecast.table.rest', { month: tableMonth(m.month) }) : tableMonth(m.month)}</th>
                <td>{formatMoney(m.fixedIncome + m.variableIncome)}</td>
                <td>{formatMoney(m.fixedExpense + m.plans)}</td>
                <td>{formatMoney(m.variableExpense)}</td>
                {#if hasScenarios}<td>{formatMoney(m.scenarios, 'EUR', true)}</td>{/if}
                <td class:neg={m.net < 0}>{formatMoney(m.net, 'EUR', true)}</td>
                <td class:neg={m.balance < 0}><strong>{formatMoney(m.balance)}</strong></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>

    <section class="block" aria-labelledby="basis-title">
      <div class="block-head">
        <h2 id="basis-title" class="with-info">
          {t('forecast.basis.title')}
          <InfoTip topic={t('forecast.basis.title')} text={t('forecast.basis.info')} />
        </h2>
      </div>
      <p class="basis-text">
        {data.basis.monthsUsed ? t('forecast.basis.text', { count: data.basis.monthsUsed }) : t('forecast.basis.none')}
      </p>
      <dl class="basis">
        <div><dt>{t('forecast.basis.fixedIncome')}</dt><dd>{formatMoney(data.basis.fixedIncome)}</dd></div>
        <div><dt>{t('forecast.basis.variableIncome')}</dt><dd>{formatMoney(data.basis.variableIncome)}</dd></div>
        <div><dt>{t('forecast.basis.fixedExpense')}</dt><dd>{formatMoney(data.basis.fixedExpense)}</dd></div>
        <div><dt>{t('forecast.basis.plans')}</dt><dd>{formatMoney(data.basis.plans)}</dd></div>
        <div><dt>{t('forecast.basis.variableExpense')}</dt><dd>{formatMoney(data.basis.variableExpense)}</dd></div>
        <div class="sum"><dt>{t('forecast.stat.perMonth')}</dt><dd>{formatMoney(perMonth, 'EUR', true)}</dd></div>
      </dl>
      <p class="foot muted"><Icon name="info" size={15} />{t('forecast.disclaimer')}</p>
    </section>
  {/if}
{/if}

<style>
  .head {
    margin-bottom: 20px;
  }

  .head p {
    margin-top: 6px;
    max-width: 64ch;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .filters {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
    font-size: var(--text-s);
  }

  .segmented {
    display: flex;
    padding: 3px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }

  .segmented button {
    flex: 1;
    height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--ink-2);
    font: inherit;
    font-size: var(--text-s);
    white-space: nowrap;
    cursor: pointer;
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgb(0 0 0 / 12%);
    font-weight: 600;
  }

  .stale {
    opacity: 0.6;
    transition: opacity 0.15s;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 20px;
  }

  .stat {
    display: grid;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .stat .label {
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
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  /* Der ⓘ-Knopf soll die Zeile nicht höher machen. */
  .stat .with-info {
    height: 18px;
  }

  .neg {
    color: var(--danger);
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .block {
    margin-bottom: 22px;
    padding: 16px 18px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .block-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-bottom: 12px;
  }

  .block-head h2 {
    font-size: var(--text-m);
  }

  .block-head .muted {
    font-size: var(--text-s);
  }

  .scenarios {
    display: grid;
    gap: 12px;
    margin: 0 0 14px;
    padding: 0;
    list-style: none;
  }

  .scenarios li {
    display: grid;
    grid-template-columns: minmax(140px, 1.4fr) auto minmax(100px, 0.8fr) minmax(130px, 1fr) minmax(120px, 0.9fr) 32px;
    align-items: end;
    gap: 10px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }

  .field {
    display: grid;
    gap: 5px;
    min-width: 0;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input,
  .field select {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface);
    color: var(--ink-2);
    cursor: pointer;
  }

  .icon-btn:hover {
    color: var(--ink);
    border-color: var(--line-strong);
  }

  .remove {
    margin-bottom: 4px;
  }

  .add {
    margin-top: 2px;
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
  }

  th,
  td {
    padding: 8px 8px;
    border-top: 1px solid var(--line);
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  thead th {
    border-top: 0;
    color: var(--ink-2);
    font-size: var(--text-xs);
    font-weight: 600;
    white-space: normal;
    vertical-align: bottom;
  }

  th:first-child {
    padding-left: 0;
    text-align: left;
  }

  tbody th {
    font-weight: 560;
  }

  td:last-child {
    padding-right: 0;
  }

  .basis-text {
    max-width: 70ch;
    margin-bottom: 12px;
    color: var(--ink-2);
    font-size: var(--text-s);
  }

  .basis {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 32px;
    margin: 0;
  }

  .basis div {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 0;
    border-top: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .basis dt {
    color: var(--ink-2);
  }

  .basis dd {
    margin: 0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .basis .sum {
    grid-column: 1 / -1;
    border-top: 1px solid var(--line-strong);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    font-size: var(--text-s);
  }

  .empty {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: 28px;
    border: 1px dashed var(--line);
    border-radius: var(--radius-l);
  }

  .empty p {
    max-width: 60ch;
  }

  .big-icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  @media (max-width: 900px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .scenarios li {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
