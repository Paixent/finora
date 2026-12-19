<!--
  Vermögen: Nettovermögen heute und im Verlauf (Besitz minus Schulden) und der
  Altersvorsorge-Rechner. Umschalten über ?ansicht=rente.
-->
<script lang="ts">
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { formatMoney, monthLabel, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { NetWorth, Retirement, RetirementInput } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import LineChart, { type ChartPoint } from '$lib/components/LineChart.svelte';

  const view = $derived(page.url.searchParams.get('ansicht') === 'rente' ? 'retirement' : 'networth');

  function show(v: 'networth' | 'retirement') {
    goto(v === 'retirement' ? '?ansicht=rente' : '?', { replaceState: true, keepFocus: true, noScroll: true });
  }

  let error = $state<string | null>(null);

  // ---------- Nettovermögen ----------

  let worth = $state<NetWorth | null>(null);
  let range = $state<'12' | '24' | 'all'>('12');
  let showTable = $state(false);

  async function loadWorth() {
    try {
      worth = await api.netWorth();
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }

  const shortMonth = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short' }));
  const shortMonthYear = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short', year: '2-digit' }));
  const tableFormat = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'short', year: 'numeric' }));
  const asDate = (m: string) => new Date(Number(m.slice(0, 4)), Number(m.slice(5, 7)) - 1, 1);

  const history = $derived.by(() => {
    const all = worth?.history ?? [];
    return range === 'all' ? all : all.slice(-Number(range) - 1);
  });

  const worthPoints = $derived<ChartPoint[]>(
    history.map((h, i) => {
      const d = asDate(h.month);
      const last = i === history.length - 1;
      return {
        label: last ? t('common.today') : t('forecast.endOf', { month: monthLabel(h.month) }),
        short: d.getMonth() === 0 || i === 0 ? shortMonthYear.format(d) : shortMonth.format(d),
        value: h.net,
        base: h.net
      };
    })
  );

  const assetAccounts = $derived((worth?.accounts ?? []).filter((a) => a.balance >= 0).sort((a, b) => b.balance - a.balance));
  const debtAccounts = $derived((worth?.accounts ?? []).filter((a) => a.balance < 0).sort((a, b) => a.balance - b.balance));
  const hasDebts = $derived(debtAccounts.length > 0 || (worth?.plans.length ?? 0) > 0);

  // ---------- Altersvorsorge ----------

  let plan = $state<Retirement | null>(null);
  let busy = $state(false);
  let saved = $state(false);
  let birthYear = $state<number | null>(null);
  let retirementAge = $state(67);
  let untilAge = $state(90);
  let desiredText = $state('');
  let pensionText = $state('');
  let otherText = $state('');
  let assetsText = $state('');
  let savingText = $state('');
  let returnRate = $state(5);
  let inflation = $state(2);

  function fillForm(r: Retirement) {
    const i = r.input;
    birthYear = i.birthYear;
    retirementAge = i.retirementAge;
    untilAge = i.untilAge;
    desiredText = i.desired ? moneyInput(i.desired) : '';
    pensionText = i.pension ? moneyInput(i.pension) : '';
    otherText = i.other ? moneyInput(i.other) : '';
    assetsText = i.assets !== null ? moneyInput(i.assets) : '';
    savingText = i.saving ? moneyInput(i.saving) : '';
    returnRate = i.returnRate;
    inflation = i.inflation;
  }

  async function loadPlan() {
    try {
      plan = await api.retirement();
      fillForm(plan);
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }

  const money = (s: string) => (s.trim() ? parseMoney(s) : 0);

  async function calculate(e: SubmitEvent) {
    e.preventDefault();
    const values = [desiredText, pensionText, otherText, savingText, assetsText].map(money);
    if (values.some((v) => v === null)) {
      error = t('errors.invalid.amount');
      return;
    }
    const [desired, pension, other, saving] = values.map((v) => Math.abs(v ?? 0));
    const input: RetirementInput = {
      birthYear,
      retirementAge,
      untilAge,
      desired,
      pension,
      other,
      assets: assetsText.trim() ? Math.abs(money(assetsText) ?? 0) : null,
      saving,
      returnRate: Number(returnRate),
      inflation: Number(inflation)
    };
    busy = true;
    try {
      plan = await api.saveRetirement(input);
      error = null;
      saved = true;
      setTimeout(() => (saved = false), 2500);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  const outcome = $derived(plan?.outcome ?? null);
  // Hochrechnungen auf den Cent wären Scheingenauigkeit: volle Euro
  const wholeFormat = $derived(new Intl.NumberFormat(i18n.locale, { style: 'currency', currency: 'EUR', maximumFractionDigits: 0 }));
  const euros = (cents: number) => wholeFormat.format(Math.round(cents / 100));
  const startYear = $derived(outcome ? new Date().getFullYear() + outcome.years : 0);
  const agePoints = $derived<ChartPoint[]>(
    (outcome?.series ?? []).map((p) => ({
      label: t('retirement.chart.age', { age: p.age }),
      short: String(p.age),
      value: p.capital,
      base: p.needed
    }))
  );
  const marker = $derived(
    outcome && outcome.years > 0 ? { index: outcome.years, label: t('retirement.chart.start') } : null
  );
  const startAge = $derived(outcome ? outcome.age + outcome.years : retirementAge);

  $effect(() => {
    if (view === 'networth' && !worth) loadWorth();
    if (view === 'retirement' && !plan) loadPlan();
  });
</script>

<header class="head">
  <div>
    <h1>{t('wealth.title')}</h1>
    <p class="muted">{view === 'networth' ? t('wealth.lead') : t('retirement.lead')}</p>
  </div>
  <div class="segmented" role="tablist" aria-label={t('wealth.title')}>
    <button role="tab" aria-selected={view === 'networth'} class:active={view === 'networth'} onclick={() => show('networth')}>{t('wealth.tab.networth')}</button>
    <button role="tab" aria-selected={view === 'retirement'} class:active={view === 'retirement'} onclick={() => show('retirement')}>{t('wealth.tab.retirement')}</button>
  </div>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if view === 'networth' && worth && !worth.accounts.length}
  <section class="empty">
    <span class="big-icon"><Icon name="layers" size={26} /></span>
    <h2>{t('wealth.empty.title')}</h2>
    <p class="muted">{t('wealth.empty.text')}</p>
    <div class="actions">
      <a class="btn primary" href="/konten"><Icon name="plus" size={16} />{t('wealth.empty.accounts')}</a>
      <a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
    </div>
  </section>
{/if}

{#if view === 'networth' && worth && worth.accounts.length}
  <div class="stats">
    <div class="stat hero">
      <span class="label">{t('wealth.stat.net')}</span>
      <strong class:negative={worth.net < 0}>{formatMoney(worth.net)}</strong>
      <span class="muted">
        {#if worth.changeMonth !== null}
          <span class="change" class:up={worth.changeMonth > 0} class:down={worth.changeMonth < 0}>{formatMoney(worth.changeMonth, 'EUR', true)}</span>
          {t('wealth.stat.sinceMonth')}
        {:else}
          {t('wealth.stat.today')}
        {/if}
      </span>
    </div>
    <div class="stat">
      <span class="label">{t('wealth.stat.assets')}</span>
      <strong>{formatMoney(worth.assets)}</strong>
      <span class="muted">{t('wealth.stat.assets.sub', { count: assetAccounts.length })}</span>
    </div>
    <div class="stat">
      <span class="label">{t('wealth.stat.debts')}</span>
      <strong>{formatMoney(worth.debts)}</strong>
      <span class="muted">{worth.debts ? t('wealth.stat.debts.sub') : t('wealth.stat.debts.none')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('wealth.stat.year')}</span>
      {#if worth.changeYear !== null}
        <strong class="change" class:up={worth.changeYear > 0} class:down={worth.changeYear < 0}>{formatMoney(worth.changeYear, 'EUR', true)}</strong>
        <span class="muted">{t('wealth.stat.year.sub')}</span>
      {:else}
        <strong class="none">–</strong>
        <span class="muted">{t('wealth.stat.year.none')}</span>
      {/if}
    </div>
  </div>

  <section class="block">
    <div class="block-head">
      <h2>{t('wealth.chart.title')}</h2>
      <div class="segmented small" role="radiogroup" aria-label={t('wealth.range')}>
        {#each [['12', t('wealth.range.12')], ['24', t('wealth.range.24')], ['all', t('wealth.range.all')]] as [value, name]}
          <button role="radio" aria-checked={range === value} class:active={range === value} onclick={() => (range = value as typeof range)}>{name}</button>
        {/each}
      </div>
    </div>
    {#if worthPoints.length > 1}
      <LineChart points={worthPoints} label={t('wealth.chart.title')} />
    {:else}
      <p class="muted few">{t('wealth.chart.few')}</p>
    {/if}
    {#if worthPoints.length > 1}<button class="link-btn table-toggle" aria-expanded={showTable} onclick={() => (showTable = !showTable)}>
      {showTable ? t('wealth.table.hide') : t('wealth.table.show')}
    </button>{/if}
    {#if showTable}
      <div class="table-wrap">
        <table class="data">
          <thead>
            <tr>
              <th scope="col">{t('wealth.table.month')}</th>
              <th scope="col" class="num">{t('wealth.stat.assets')}</th>
              <th scope="col" class="num">{t('wealth.stat.debts')}</th>
              <th scope="col" class="num">{t('wealth.stat.net')}</th>
            </tr>
          </thead>
          <tbody>
            {#each history.slice().reverse() as h (h.month)}
              <tr>
                <th scope="row">{tableFormat.format(asDate(h.month))}</th>
                <td class="num">{formatMoney(h.assets)}</td>
                <td class="num">{h.debts ? formatMoney(-h.debts) : '–'}</td>
                <td class="num strong" class:negative={h.net < 0}>{formatMoney(h.net)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <div class="columns">
    <section class="block">
      <div class="block-head"><h2>{t('wealth.assets.title')}</h2><strong class="sum">{formatMoney(worth.assets)}</strong></div>
      {#if assetAccounts.length}
        <ul class="rows">
          {#each assetAccounts as a (a.accountId)}
            <li>
              <span class="what"><strong>{a.name}</strong><span class="muted">{t(`accounts.kind.${a.kind}`)}</span></span>
              <span class="amount">{formatMoney(a.balance)}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">{t('wealth.assets.none')}</p>
      {/if}
    </section>
    <section class="block">
      <div class="block-head"><h2>{t('wealth.debts.title')}</h2><strong class="sum">{formatMoney(worth.debts ? -worth.debts : 0)}</strong></div>
      {#if hasDebts}
        <ul class="rows">
          {#each debtAccounts as a (a.accountId)}
            <li>
              <span class="what"><strong>{a.name}</strong><span class="muted">{t(`accounts.kind.${a.kind}`)}</span></span>
              <span class="amount negative">{formatMoney(a.balance)}</span>
            </li>
          {/each}
          {#each worth.plans as p (p.planId)}
            <li>
              <a class="what" href="/vertraege"><strong>{p.name}</strong><span class="muted">{t('wealth.debts.plan')}</span></a>
              <span class="amount negative">{formatMoney(-p.remaining)}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">{t('wealth.debts.none')}</p>
      {/if}
    </section>
  </div>

  <p class="foot muted"><Icon name="info" size={15} />{t('wealth.foot')}</p>
{/if}

{#if view === 'retirement' && plan}
  <div class="retire">
    <form class="block form" onsubmit={calculate}>
      <h2>{t('retirement.form.title')}</h2>
      <div class="grid three">
        <label class="field">
          <span>{t('retirement.field.birthYear')}</span>
          <input type="number" min="1920" max={new Date().getFullYear() - 15} step="1" inputmode="numeric" bind:value={birthYear} required placeholder="1990" />
        </label>
        <label class="field">
          <span>{t('retirement.field.retirementAge')}</span>
          <input type="number" min="50" max="80" step="1" inputmode="numeric" bind:value={retirementAge} required />
        </label>
        <div class="field">
          <span class="with-info">
            <label for="r-until">{t('retirement.field.untilAge')}</label>
            <InfoTip topic={t('retirement.field.untilAge')} text={t('retirement.field.untilAge.info')} />
          </span>
          <input id="r-until" type="number" min="51" max="110" step="1" inputmode="numeric" bind:value={untilAge} required />
        </div>
      </div>

      <h3>{t('retirement.form.income')}</h3>
      <div class="grid three">
        <div class="field">
          <span class="with-info">
            <label for="r-desired">{t('retirement.field.desired')}</label>
            <InfoTip topic={t('retirement.field.desired')} text={t('retirement.field.desired.info')} />
          </span>
          <input id="r-desired" type="text" inputmode="decimal" placeholder="0,00" bind:value={desiredText} />
          {#if plan.income > 0}
            <button type="button" class="link-btn hint" onclick={() => (desiredText = moneyInput(Math.round((plan!.income * 0.8) / 100) * 100))}>
              {t('retirement.desiredHint', { amount: formatMoney(Math.round((plan.income * 0.8) / 100) * 100) })}
            </button>
          {/if}
        </div>
        <div class="field">
          <span class="with-info">
            <label for="r-pension">{t('retirement.field.pension')}</label>
            <InfoTip topic={t('retirement.field.pension')} text={t('retirement.field.pension.info')} />
          </span>
          <input id="r-pension" type="text" inputmode="decimal" placeholder="0,00" bind:value={pensionText} />
        </div>
        <div class="field">
          <span class="with-info">
            <label for="r-other">{t('retirement.field.other')}</label>
            <InfoTip topic={t('retirement.field.other')} text={t('retirement.field.other.info')} />
          </span>
          <input id="r-other" type="text" inputmode="decimal" placeholder="0,00" bind:value={otherText} />
        </div>
      </div>

      <h3>{t('retirement.form.saving')}</h3>
      <div class="grid four">
        <div class="field">
          <span class="with-info">
            <label for="r-assets">{t('retirement.field.assets')}</label>
            <InfoTip topic={t('retirement.field.assets')} text={t('retirement.field.assets.info')} />
          </span>
          <input id="r-assets" type="text" inputmode="decimal" placeholder={moneyInput(plan.depots)} bind:value={assetsText} />
        </div>
        <label class="field">
          <span>{t('retirement.field.saving')}</span>
          <input type="text" inputmode="decimal" placeholder="0,00" bind:value={savingText} />
        </label>
        <div class="field">
          <span class="with-info">
            <label for="r-return">{t('retirement.field.return')}</label>
            <InfoTip topic={t('retirement.field.return')} text={t('retirement.field.return.info')} />
          </span>
          <div class="unit"><input id="r-return" type="number" min="-5" max="15" step="0.1" bind:value={returnRate} required /><span>%</span></div>
        </div>
        <div class="field">
          <span class="with-info">
            <label for="r-inflation">{t('retirement.field.inflation')}</label>
            <InfoTip topic={t('retirement.field.inflation')} text={t('retirement.field.inflation.info')} />
          </span>
          <div class="unit"><input id="r-inflation" type="number" min="-2" max="10" step="0.1" bind:value={inflation} required /><span>%</span></div>
        </div>
      </div>
      <div class="form-foot">
        <span class="muted small">{t('retirement.form.privacy')}</span>
        {#if saved}<span class="saved"><Icon name="check" size={15} />{t('retirement.saved')}</span>{/if}
        <button class="btn primary" type="submit" disabled={busy}>{t('retirement.calculate')}</button>
      </div>
    </form>

    {#if outcome}
      <section class="verdict" class:ok={outcome.shortfall <= 0} class:short={outcome.shortfall > 0}>
        <span class="verdict-icon"><Icon name={outcome.shortfall <= 0 ? 'check' : 'alert'} size={20} /></span>
        <div>
          {#if outcome.gap === 0}
            <strong>{t('retirement.verdict.noGap')}</strong>
            <p>{t('retirement.verdict.noGap.text')}</p>
          {:else if outcome.shortfall <= 0}
            <strong>{t('retirement.verdict.ok', { amount: euros(-outcome.shortfall), age: startAge })}</strong>
            <p>{t('retirement.verdict.ok.text', { payout: euros(outcome.possiblePayout), gap: euros(outcome.gap) })}</p>
          {:else}
            <strong>{t('retirement.verdict.short', { amount: euros(outcome.shortfall), age: startAge })}</strong>
            <p>
              {#if outcome.neededSaving !== null}
                {t('retirement.verdict.short.text', { amount: euros(outcome.neededSaving) })}
              {:else}
                {t('retirement.verdict.short.now')}
              {/if}
              {#if outcome.lastsUntil !== null}{' '}{t('retirement.verdict.lasts', { age: outcome.lastsUntil })}{/if}
            </p>
          {/if}
        </div>
      </section>

      <div class="stats">
        <div class="stat">
          <span class="label with-info">{t('retirement.stat.gap')}<InfoTip topic={t('retirement.stat.gap')} text={t('retirement.stat.gap.info')} /></span>
          <strong>{euros(outcome.gap)}</strong>
          <span class="muted">{t('retirement.perMonth')}</span>
        </div>
        <div class="stat">
          <span class="label with-info">{t('retirement.stat.needed', { age: startAge })}<InfoTip topic={t('retirement.stat.needed', { age: startAge })} text={t('retirement.stat.needed.info', { years: outcome.payoutYears })} /></span>
          <strong>{euros(outcome.neededCapital)}</strong>
          <span class="muted">{t('retirement.stat.nominal', { amount: euros(outcome.neededCapitalNominal), year: startYear })}</span>
        </div>
        <div class="stat">
          <span class="label">{t('retirement.stat.projected', { age: startAge })}</span>
          <strong>{euros(outcome.projectedCapital)}</strong>
          <span class="muted">{t('retirement.stat.projected.sub', { amount: euros(plan.assets) })}</span>
        </div>
        <div class="stat">
          <span class="label">{t('retirement.stat.saving')}</span>
          <strong>{outcome.neededSaving !== null ? euros(outcome.neededSaving) : '–'}</strong>
          <span class="muted">{t('retirement.stat.saving.sub', { amount: euros(plan.input.saving) })}</span>
        </div>
      </div>

      <section class="block">
        <div class="block-head">
          <h2>{t('retirement.chart.title')}</h2>
          <span class="muted">{t('retirement.chart.lead', { rate: outcome.realRate.toLocaleString(i18n.locale, { maximumFractionDigits: 2 }) })}</span>
        </div>
        <LineChart
          points={agePoints}
          compare
          {marker}
          label={t('retirement.chart.title')}
          hint={t('retirement.chart.keys')}
          names={{ main: t('retirement.series.mine'), base: t('retirement.series.needed') }}
          format={euros}
        />
      </section>
    {:else}
      <section class="empty">
        <span class="big-icon"><Icon name="layers" size={26} /></span>
        <h2>{t('retirement.empty.title')}</h2>
        <p class="muted">{t('retirement.empty.text')}</p>
      </section>
    {/if}

    <p class="foot muted"><Icon name="info" size={15} />{t('retirement.foot')}</p>
  </div>
{/if}

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 24px;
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

  .segmented.small button {
    height: 26px;
    padding: 0 10px;
    font-size: var(--text-xs);
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgb(0 0 0 / 12%);
    font-weight: 600;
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
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-2);
  }

  .stat .with-info {
    height: 18px;
  }

  .stat strong {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }

  .stat.hero strong {
    font-size: var(--text-2xl);
  }

  .stat strong.none {
    color: var(--ink-3);
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  .change {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .change.up {
    color: var(--ok);
  }

  .change.down {
    color: var(--danger);
  }

  .negative {
    color: var(--danger);
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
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

  .block-head .muted {
    font-size: var(--text-s);
  }

  .sum {
    font-variant-numeric: tabular-nums;
  }

  .few {
    padding: 24px 0;
    font-size: var(--text-s);
  }

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .table-toggle {
    margin-top: 10px;
  }

  .table-wrap {
    margin-top: 10px;
    overflow-x: auto;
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
    border-top: 0;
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

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
  }

  .what {
    display: grid;
    gap: 1px;
    min-width: 0;
    color: inherit;
    text-decoration: none;
  }

  a.what:hover strong {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .what strong {
    font-weight: 560;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what .muted {
    font-size: var(--text-xs);
  }

  .amount {
    flex: none;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  /* Altersvorsorge */

  .form {
    display: grid;
    gap: 14px;
  }

  .form h2 {
    font-size: var(--text-m);
  }

  .form h3 {
    margin-top: 4px;
    font-size: var(--text-s);
    font-weight: 650;
    color: var(--ink-2);
  }

  .grid {
    display: grid;
    gap: 12px;
    align-items: start;
  }

  .grid.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .grid.four {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }

  .field {
    display: grid;
    gap: 5px;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  /* Gleich hohe Beschriftungen, auch mit Info-Knopf */
  .field > span:first-child {
    display: flex;
    align-items: center;
    height: 20px;
  }

  .unit {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .unit span {
    font-weight: 400;
  }

  .hint {
    justify-self: start;
    font-weight: 400;
    text-align: left;
  }

  .form-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 14px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }

  .form-foot .small {
    margin-right: auto;
    font-size: var(--text-xs);
  }

  .saved {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--text-s);
    color: var(--ok);
  }

  .verdict {
    --tone: var(--ok);
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 14px;
    align-items: start;
    margin-bottom: 20px;
    padding: 16px 18px;
    border: 1px solid color-mix(in srgb, var(--tone) 35%, var(--line));
    border-radius: var(--radius-l);
    background: color-mix(in srgb, var(--tone) 8%, var(--surface));
  }

  .verdict.short {
    --tone: var(--warn);
  }

  .verdict strong {
    font-size: var(--text-m);
  }

  .verdict p {
    margin-top: 4px;
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .verdict-icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--tone) 18%, var(--surface));
    color: var(--tone);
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
    .stats,
    .grid.four {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .columns,
    .grid.three {
      grid-template-columns: 1fr;
    }
  }
</style>
