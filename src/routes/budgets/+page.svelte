<!--
  Budgets: ein Monatsbetrag pro Ausgaben-Kategorie mit Ampel, Vorschläge aus den
  Durchschnittswerten der letzten Monate.
-->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { category, categoryColor, categoryPath, currentMonth, formatMoney, ledger, monthLabel, monthRange } from '$lib/ledger.svelte';
  import type { Budget, BudgetStatus, BudgetSuggestion } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import BudgetDialog from '$lib/components/planning/BudgetDialog.svelte';

  let offset = $state(0);
  let budgets = $state<Budget[]>([]);
  let suggestions = $state<BudgetSuggestion[]>([]);
  let loaded = $state(false);
  let refreshing = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);

  let dialogOpen = $state(false);
  let current = $state<Budget | null>(null);
  let preset = $state<BudgetSuggestion | null>(null);

  const month = $derived(currentMonth(offset));
  const isCurrent = $derived(offset === 0);

  async function load() {
    refreshing = true;
    try {
      [budgets, suggestions] = await Promise.all([api.budgets(month), api.budgetSuggestions()]);
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      loaded = true;
      refreshing = false;
    }
  }

  $effect(() => {
    month;
    load();
  });

  function edit(b: Budget | null, s: BudgetSuggestion | null = null) {
    current = b;
    preset = s;
    dialogOpen = true;
  }

  async function adopt(list: BudgetSuggestion[]) {
    busy = true;
    try {
      for (const s of list) await api.saveBudget({ categoryId: s.categoryId, amount: s.amount });
      await load();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  // Oberkategorie und Unterkategorie mit eigenem Budget würden doppelt zählen.
  const counted = $derived(
    budgets.filter((b) => {
      const parent = category(b.categoryId)?.parentId;
      return !parent || !budgets.some((x) => x.categoryId === parent);
    })
  );
  const total = $derived(counted.reduce((s, b) => s + b.amount, 0));
  const spent = $derived(counted.reduce((s, b) => s + b.spent, 0));
  const okCount = $derived(budgets.filter((b) => b.status === 'ok').length);
  const daysLeft = $derived.by(() => {
    const now = new Date();
    const last = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
    return last - now.getDate();
  });

  const sorted = $derived(
    budgets.slice().sort((a, b) => rank(a.status) - rank(b.status) || b.percent - a.percent || categoryPath(a.categoryId).localeCompare(categoryPath(b.categoryId)))
  );

  function rank(s: BudgetStatus) {
    return s === 'over' ? 0 : s === 'warn' ? 1 : 2;
  }

  const statusIcon: Record<BudgetStatus, string> = { ok: 'check', warn: 'alert', over: 'alert' };

  function txLink(categoryId: string) {
    const r = monthRange(month);
    return `/umsaetze?kategorie=${categoryId}&von=${r.from}&bis=${r.to}`;
  }

  const empty = $derived(loaded && !budgets.length);
</script>

<header class="head">
  <div>
    <h1>{t('budgets.title')}</h1>
    <p class="muted">{t('budgets.lead')}</p>
  </div>
  <div class="actions">
    <button class="btn primary" onclick={() => edit(null)}><Icon name="plus" size={16} />{t('budgets.add')}</button>
  </div>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if budgets.length}
  <div class="month-nav">
    <button class="icon-btn" aria-label={t('overview.prevMonth')} onclick={() => offset--}>
      <span class="flip"><Icon name="arrow" size={16} /></span>
    </button>
    <h2>{monthLabel(month)}</h2>
    <button class="icon-btn" aria-label={t('overview.nextMonth')} disabled={offset >= 0} onclick={() => offset++}>
      <Icon name="arrow" size={16} />
    </button>
    {#if offset !== 0}<button class="link-btn" onclick={() => (offset = 0)}>{t('overview.thisMonth')}</button>{/if}
  </div>

  <div class="stats" class:stale={refreshing}>
    <div class="stat">
      <span class="label">{t('budgets.stat.budget')}</span>
      <strong>{formatMoney(total)}</strong>
      <span class="muted">{t('budgets.perMonth')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('budgets.stat.spent')}</span>
      <strong>{formatMoney(spent)}</strong>
      <span class="muted">{t('budgets.stat.spent.sub', { percent: total ? Math.round((spent / total) * 100) : 0 })}</span>
    </div>
    <div class="stat">
      <span class="label">{spent > total ? t('budgets.stat.over') : t('budgets.stat.left')}</span>
      <strong class:over={spent > total}>{formatMoney(Math.abs(total - spent))}</strong>
      <span class="muted">{isCurrent ? t('budgets.stat.days', { count: daysLeft }) : t('budgets.stat.closed')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('budgets.stat.ok')}</span>
      <strong>{t('budgets.stat.ok.value', { ok: okCount, count: budgets.length })}</strong>
      <span class="muted">{t('budgets.stat.ok.sub')}</span>
    </div>
  </div>

  <section class="block" class:stale={refreshing} aria-labelledby="budgets-list">
    <div class="block-head">
      <h2 id="budgets-list">{t('budgets.list.title')}</h2>
      {#if isCurrent}
        <span class="legend muted">
          <span class="pace-key" aria-hidden="true"></span>
          {t('budgets.pace')}
          <InfoTip topic={t('budgets.pace')} text={t('budgets.pace.info')} />
        </span>
      {/if}
    </div>
    <ul class="meters">
      {#each sorted as b (b.id)}
        <li>
          <button class="meter" onclick={() => edit(b)} aria-label={t('budgets.aria', {
            category: categoryPath(b.categoryId),
            spent: formatMoney(b.spent),
            amount: formatMoney(b.amount),
            status: t(`budgets.status.${b.status}`)
          })}>
            <span class="name">
              <span class="dot" style:background={categoryColor(b.categoryId)}></span>
              <strong>{categoryPath(b.categoryId)}</strong>
            </span>
            <span class="figure">
              <strong>{formatMoney(b.spent)}</strong>
              <span class="muted">{t('budgets.ofAmount', { amount: formatMoney(b.amount) })}</span>
            </span>
            <span class="track {b.status}">
              <span class="fill" style:width={`${Math.min(100, b.percent)}%`}></span>
              {#if isCurrent && b.elapsed > 0 && b.elapsed < 100}<span class="pace" style:left={`${b.elapsed}%`}></span>{/if}
            </span>
            <span class="meta">
              <span class="status {b.status}">
                <Icon name={statusIcon[b.status]} size={14} />
                {t(`budgets.status.${b.status}`)}
              </span>
              <span class="muted">
                {b.spent > b.amount ? t('budgets.overBy', { amount: formatMoney(b.spent - b.amount) }) : t('budgets.left', { amount: formatMoney(b.amount - b.spent) })}
                {#if b.average > 0}{' · '}{t('budgets.average', { amount: formatMoney(b.average) })}{/if}
              </span>
            </span>
          </button>
          <a class="tx" href={txLink(b.categoryId)} title={t('budgets.transactions')} aria-label={t('budgets.transactions')}>
            <Icon name="list" size={16} />
          </a>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if suggestions.length}
  <section class="block">
    <div class="block-head">
      <h2 class="with-info">
        {t('budgets.suggestions.title')}
        <InfoTip topic={t('budgets.suggestions.title')} text={t('budgets.suggestions.info')} />
      </h2>
      <span class="muted">{t('budgets.suggestions.lead', { count: suggestions.length })}</span>
    </div>
    <ul class="suggestions">
      {#each suggestions as s (s.categoryId)}
        <li>
          <span class="name">
            <span class="dot" style:background={categoryColor(s.categoryId)}></span>
            <span class="what">
              <strong>{categoryPath(s.categoryId)}</strong>
              <span class="muted">{t('budgets.suggestions.average', { amount: formatMoney(s.average) })}</span>
            </span>
          </span>
          <strong class="amount">{formatMoney(s.amount)}</strong>
          <span class="buttons">
            <button class="btn small" disabled={busy} onclick={() => adopt([s])}>{t('budgets.suggestions.adopt')}</button>
            <button class="link-btn" onclick={() => edit(null, s)}>{t('budgets.suggestions.adjust')}</button>
          </span>
        </li>
      {/each}
    </ul>
    {#if suggestions.length > 1}
      <button class="link-btn more" disabled={busy} onclick={() => adopt(suggestions)}>{t('budgets.suggestions.all')}</button>
    {/if}
  </section>
{/if}

{#if empty}
  <section class="empty">
    <span class="big-icon"><Icon name="gauge" size={26} /></span>
    <h2>{t('budgets.empty.title')}</h2>
    <p class="muted">{t('budgets.empty.text')}</p>
    {#if !suggestions.length}<p class="muted">{t('budgets.empty.noData')}</p>{/if}
    <div class="actions">
      <button class="btn primary" onclick={() => edit(null)}><Icon name="plus" size={16} />{t('budgets.add')}</button>
      {#if !ledger.accounts.length}<a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>{/if}
    </div>
  </section>
{/if}

{#if loaded}
  <p class="foot muted"><Icon name="info" size={15} />{t('budgets.foot')}</p>
{/if}

<BudgetDialog bind:open={dialogOpen} budget={current} {preset} taken={budgets.map((b) => b.categoryId)} onsaved={load} />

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
    max-width: 60ch;
  }

  .actions {
    display: flex;
    flex: none;
    gap: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .month-nav {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 14px;
  }

  .month-nav h2 {
    min-width: 11ch;
    font-size: var(--text-l);
    text-align: center;
  }

  .month-nav .link-btn {
    margin-left: 10px;
  }

  .flip {
    display: grid;
    transform: scaleX(-1);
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

  .icon-btn:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--line-strong);
  }

  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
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

  .stat strong.over {
    color: var(--danger);
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .block {
    margin-bottom: 26px;
    padding: 16px 18px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .block-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    margin-bottom: 8px;
  }

  .block-head h2 {
    font-size: var(--text-m);
  }

  .block-head .muted {
    font-size: var(--text-s);
  }

  .legend {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .pace-key {
    width: 2px;
    height: 14px;
    border-radius: 1px;
    background: var(--ink-2);
  }

  .meters,
  .suggestions {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .meters li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 36px;
    align-items: center;
    gap: 6px;
    border-top: 1px solid var(--line);
  }

  .meter {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px 16px;
    padding: 12px 4px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .meter:hover {
    background: var(--surface-2);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .name strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }

  .figure {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-variant-numeric: tabular-nums;
  }

  .figure .muted {
    font-size: var(--text-s);
  }

  /* Meter: Spur ist eine hellere Stufe derselben Statusfarbe. */
  .track {
    --tone: var(--ok);
    position: relative;
    grid-column: 1 / -1;
    height: 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--tone) 16%, var(--surface));
  }

  .track.warn {
    --tone: var(--warn);
  }

  .track.over {
    --tone: var(--danger);
  }

  .fill {
    display: block;
    height: 100%;
    min-width: 4px;
    border-radius: inherit;
    background: var(--tone);
  }

  .pace {
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 2px;
    margin-left: -1px;
    border-radius: 1px;
    background: var(--ink-2);
    box-shadow: 0 0 0 2px var(--surface);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    grid-column: 1 / -1;
    font-size: var(--text-s);
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 600;
    color: var(--ok);
  }

  .status.warn {
    color: var(--warn);
  }

  .status.over {
    color: var(--danger);
  }

  .tx {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-s);
    color: var(--ink-3);
  }

  .tx:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .suggestions li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 16px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }

  .what {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .what .muted {
    font-size: var(--text-s);
  }

  .amount {
    font-variant-numeric: tabular-nums;
  }

  .buttons {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .btn.small {
    height: 32px;
    padding: 0 12px;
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

  .more {
    margin: 10px 0 4px;
  }

  .empty {
    display: grid;
    justify-items: start;
    gap: 8px;
    margin-bottom: 26px;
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

  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-s);
  }

  @media (max-width: 900px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
