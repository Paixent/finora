<!--
  Verträge und Raten: erkannte wiederkehrende Zahlungen, Abos und Verträge mit
  Kündigungsfristen, Ratenkäufe und BNPL mit Restschuld.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { contractIcon, contractKindName, daysUntil, intervalName, planKindName } from '$lib/commitments';
  import { t } from '$lib/i18n/index.svelte';
  import { categoryPath, formatDay, formatMoney, ledger } from '$lib/ledger.svelte';
  import type { CommitmentsSummary, Contract, ContractInput, Plan, RecurringSuggestion } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import ContractDialog from '$lib/components/contracts/ContractDialog.svelte';
  import PlanDialog from '$lib/components/contracts/PlanDialog.svelte';
  import Money from '$lib/components/ledger/Money.svelte';

  let contracts = $state<Contract[]>([]);
  let plans = $state<Plan[]>([]);
  let suggestions = $state<RecurringSuggestion[]>([]);
  let summary = $state<CommitmentsSummary | null>(null);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let showAllSuggestions = $state(false);
  let showEnded = $state(false);

  let contractOpen = $state(false);
  let currentContract = $state<Contract | null>(null);
  let preset = $state<Partial<ContractInput> | null>(null);
  let dismissKey = $state<string | null>(null);
  let planOpen = $state(false);
  let currentPlan = $state<Plan | null>(null);

  async function load() {
    try {
      [contracts, plans, suggestions, summary] = await Promise.all([
        api.contracts(),
        api.plans(),
        api.recurringSuggestions(),
        api.commitments()
      ]);
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      loaded = true;
    }
  }

  onMount(() => {
    load();
    const q = new URLSearchParams(location.search);
    if (q.get('neu') === 'vertrag') editContract(null);
    if (q.get('neu') === 'rate') editPlan(null);
  });

  function editContract(c: Contract | null) {
    currentContract = c;
    preset = null;
    dismissKey = null;
    contractOpen = true;
  }

  function adopt(s: RecurringSuggestion) {
    currentContract = null;
    dismissKey = s.key;
    preset = {
      name: s.name,
      kind: s.kind,
      amount: s.amount,
      interval: s.interval,
      accountId: s.accountId,
      categoryId: s.categoryId,
      matchPattern: s.pattern
    };
    contractOpen = true;
  }

  async function dismiss(s: RecurringSuggestion) {
    suggestions = suggestions.filter((x) => x.key !== s.key);
    try {
      await api.dismissSuggestion(s.key, s.name);
      summary = await api.commitments();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function resetSuggestions() {
    await api.resetSuggestions();
    await load();
  }

  function editPlan(p: Plan | null) {
    currentPlan = p;
    planOpen = true;
  }

  const active = $derived(contracts.filter((c) => c.active));
  const ended = $derived(contracts.filter((c) => !c.active));
  const expenses = $derived(sortByDue(active.filter((c) => c.currentAmount < 0)));
  const income = $derived(sortByDue(active.filter((c) => c.currentAmount > 0)));
  const openPlans = $derived(plans.filter((p) => !p.done));
  const donePlans = $derived(plans.filter((p) => p.done));
  const visibleSuggestions = $derived(showAllSuggestions ? suggestions : suggestions.slice(0, 4));
  const empty = $derived(loaded && !contracts.length && !plans.length && !suggestions.length);

  function sortByDue(list: Contract[]) {
    return list.slice().sort((a, b) => (a.dueDate ?? '9999').localeCompare(b.dueDate ?? '9999') || a.name.localeCompare(b.name));
  }

  function dueText(c: Contract): string {
    if (!c.dueDate) return '';
    const days = daysUntil(c.dueDate);
    if (days === 0) return t('contracts.due.today');
    if (days === 1) return t('contracts.due.tomorrow');
    return formatDay(c.dueDate, 'short');
  }

  function cancelSoon(c: Contract) {
    return c.cancelBy !== null && daysUntil(c.cancelBy) <= 60 && daysUntil(c.cancelBy) >= 0;
  }
</script>

<header class="head">
  <div>
    <h1>{t('contracts.title')}</h1>
    <p class="muted">{t('contracts.lead')}</p>
  </div>
  <div class="actions">
    <button class="btn" onclick={() => editPlan(null)}><Icon name="plus" size={16} />{t('plans.add')}</button>
    <button class="btn primary" onclick={() => editContract(null)}><Icon name="plus" size={16} />{t('contracts.add')}</button>
  </div>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if summary && (summary.contracts || summary.openPlans)}
  <div class="stats">
    <div class="stat">
      <span class="label with-info">{t('contracts.stat.fixed')}<InfoTip topic={t('contracts.stat.fixed')} text={t('contracts.stat.fixed.info')} /></span>
      <strong>{formatMoney(Math.abs(summary.fixedMonthly))}</strong>
      <span class="muted">{t('contracts.perMonth')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('contracts.stat.plans')}</span>
      <strong>{formatMoney(Math.abs(summary.plansMonthly))}</strong>
      <span class="muted">{t('contracts.perMonth')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('contracts.stat.debt')}</span>
      <strong>{formatMoney(summary.debt)}</strong>
      <span class="muted">{t('contracts.stat.debt.sub', { count: summary.openPlans })}</span>
    </div>
    <div class="stat">
      <span class="label">{t('contracts.stat.income')}</span>
      <strong class="in">{formatMoney(summary.incomeMonthly)}</strong>
      <span class="muted">{t('contracts.perMonth')}</span>
    </div>
  </div>
{/if}

{#if summary?.reminders.length}
  <ul class="reminders">
    {#each summary.reminders as r (r.id)}
      <li class="notice warn">
        <Icon name="alert" size={16} />
        <span>
          {r.daysLeft === 0
            ? t('contracts.reminder.today', { name: r.name })
            : t('contracts.reminder', { name: r.name, date: formatDay(r.cancelBy), count: r.daysLeft })}
          {#if r.termEnd}<span class="muted">{t('contracts.reminder.end', { date: formatDay(r.termEnd) })}</span>{/if}
        </span>
      </li>
    {/each}
  </ul>
{/if}

{#if suggestions.length}
  <section class="block">
    <div class="block-head">
      <h2 class="with-info">
        {t('contracts.suggestions.title')}
        <InfoTip topic={t('contracts.suggestions.title')} text={t('contracts.suggestions.info')} />
      </h2>
      <span class="muted">{t('contracts.suggestions.lead', { count: suggestions.length })}</span>
    </div>
    <ul class="suggestions">
      {#each visibleSuggestions as s (s.key)}
        <li>
          <span class="icon"><Icon name={contractIcon[s.kind]} size={17} /></span>
          <div class="what">
            <strong>{s.name}</strong>
            <span class="muted">
              {intervalName(s.interval)} · {t('contracts.suggestions.seen', { count: s.count, date: formatDay(s.firstDate, 'short') })}
              {#if s.categoryId}{' · '}{categoryPath(s.categoryId)}{/if}
            </span>
            {#if s.previousAmount !== null && s.amount < 0}
              <span class="badge warn">{t('contracts.priceChanged', { from: formatMoney(Math.abs(s.previousAmount)) })}</span>
            {/if}
          </div>
          <div class="amount">
            <Money cents={s.amount} strong />
            <span class="muted">{contractKindName(s.kind)}</span>
          </div>
          <div class="buttons">
            <button class="btn small" onclick={() => adopt(s)}>{t('contracts.suggestions.adopt')}</button>
            <button class="link-btn" onclick={() => dismiss(s)}>{t('contracts.suggestions.dismiss')}</button>
          </div>
        </li>
      {/each}
    </ul>
    {#if suggestions.length > 4}
      <button class="link-btn more" onclick={() => (showAllSuggestions = !showAllSuggestions)}>
        {showAllSuggestions ? t('contracts.suggestions.less') : t('contracts.suggestions.more', { count: suggestions.length - 4 })}
      </button>
    {/if}
  </section>
{/if}

{#if empty}
  <section class="empty">
    <span class="big-icon"><Icon name="file" size={26} /></span>
    <h2>{t('contracts.empty.title')}</h2>
    <p class="muted">{ledger.accounts.length ? t('contracts.empty.text') : t('contracts.empty.noData')}</p>
    <div class="actions">
      <button class="btn primary" onclick={() => editContract(null)}><Icon name="plus" size={16} />{t('contracts.add')}</button>
      {#if !ledger.accounts.length}<a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>{/if}
    </div>
  </section>
{/if}

{#snippet contractRow(c: Contract)}
  <li>
    <button class="row" onclick={() => editContract(c)}>
      <span class="icon"><Icon name={contractIcon[c.kind]} size={17} /></span>
      <span class="what">
        <strong>{c.name}</strong>
        <span class="muted">
          {contractKindName(c.kind)} · {intervalName(c.interval)}
          {#if c.lastDate}{' · '}{t('contracts.last', { date: formatDay(c.lastDate, 'short') })}{/if}
        </span>
        <span class="badges">
          {#if c.previousAmount !== null && c.currentAmount < 0}<span class="badge warn">{t('contracts.priceChanged', { from: formatMoney(Math.abs(c.previousAmount)) })}</span>{/if}
          {#if cancelSoon(c)}<span class="badge danger">{t('contracts.cancelBy', { date: formatDay(c.cancelBy, 'short') })}</span>
          {:else if c.cancelBy}<span class="badge">{t('contracts.cancelBy', { date: formatDay(c.cancelBy, 'short') })}</span>{/if}
        </span>
      </span>
      <span class="due">
        {#if c.dueDate}<span class="muted">{t('contracts.next')}</span> {dueText(c)}{/if}
      </span>
      <span class="amount">
        <Money cents={c.currentAmount} strong />
        {#if c.interval !== 'monthly'}<span class="muted">{t('contracts.monthlyShort', { amount: formatMoney(Math.abs(c.monthly)) })}</span>{/if}
      </span>
    </button>
  </li>
{/snippet}

{#if contracts.length}
  <section class="block">
    <div class="block-head">
      <h2>{t('contracts.section.expenses')}</h2>
      {#if summary}<span class="muted">{t('contracts.sumPerMonth', { amount: formatMoney(Math.abs(summary.fixedMonthly)) })}</span>{/if}
    </div>
    {#if expenses.length}
      <ul class="list">{#each expenses as c (c.id)}{@render contractRow(c)}{/each}</ul>
    {:else}
      <p class="muted">{t('contracts.section.expenses.empty')}</p>
    {/if}
    {#if income.length}
      <div class="block-head sub">
        <h2>{t('contracts.section.income')}</h2>
      </div>
      <ul class="list">{#each income as c (c.id)}{@render contractRow(c)}{/each}</ul>
    {/if}
    {#if ended.length}
      <button class="link-btn more" onclick={() => (showEnded = !showEnded)}>
        {showEnded ? t('contracts.ended.hide') : t('contracts.ended.show', { count: ended.length })}
      </button>
      {#if showEnded}<ul class="list ended">{#each ended as c (c.id)}{@render contractRow(c)}{/each}</ul>{/if}
    {/if}
  </section>
{/if}

{#if plans.length}
  <section class="block">
    <div class="block-head">
      <h2 class="with-info">{t('plans.title')}<InfoTip topic={t('plans.title')} text={t('plans.info')} /></h2>
      {#if summary?.debt}<span class="muted">{t('plans.debt', { amount: formatMoney(summary.debt) })}</span>{/if}
    </div>
    <div class="plans">
      {#each openPlans as p (p.id)}
        <button class="plan" onclick={() => editPlan(p)}>
          <span class="plan-top">
            <strong>{p.name}</strong>
            <span class="muted">{planKindName(p.kind)}{p.provider ? ` · ${p.provider}` : ''}</span>
          </span>
          <span class="progress" role="progressbar" aria-valuemin="0" aria-valuemax={p.count} aria-valuenow={p.paidCount} aria-label={t('plans.progress', { paid: p.paidCount, count: p.count })}>
            <span style:width={`${(p.paidCount / p.count) * 100}%`}></span>
          </span>
          <span class="plan-meta">
            <span>{t('plans.progress', { paid: p.paidCount, count: p.count })}</span>
            <span>{t('plans.remaining', { amount: formatMoney(p.remainingAmount) })}</span>
          </span>
          {#if p.nextDate && p.nextAmount !== null}
            <span class="muted next">{t('plans.next', { date: formatDay(p.nextDate), amount: formatMoney(p.nextAmount) })}</span>
          {/if}
          <span class="muted next">
            {t('plans.end', { date: formatDay(p.endDate) })}
            {#if p.interest !== null}{' · '}{p.interest > 0 ? t('plans.interest', { amount: formatMoney(p.interest) }) : t('plans.interestFree')}{/if}
          </span>
        </button>
      {/each}
    </div>
    {#if donePlans.length}
      <h3 class="done-head">{t('plans.done')}</h3>
      <ul class="list ended">
        {#each donePlans as p (p.id)}
          <li>
            <button class="row" onclick={() => editPlan(p)}>
              <span class="icon"><Icon name="check" size={17} /></span>
              <span class="what"><strong>{p.name}</strong><span class="muted">{planKindName(p.kind)}{p.provider ? ` · ${p.provider}` : ''}</span></span>
              <span class="due muted">{formatDay(p.paidOffAt ?? p.endDate, 'short')}</span>
              <span class="amount"><Money cents={-p.total} /></span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

{#if loaded && !empty}
  <p class="foot muted">
    <Icon name="info" size={15} />
    {t('contracts.foot')}
    <button class="link-btn" onclick={resetSuggestions}>{t('contracts.suggestions.reset')}</button>
  </p>
{/if}

<ContractDialog bind:open={contractOpen} contract={currentContract} {preset} {dismissKey} onsaved={load} />
<PlanDialog bind:open={planOpen} plan={currentPlan} onsaved={load} />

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
    font-variant-numeric: tabular-nums;
  }

  .stat strong.in {
    color: var(--ok);
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  /* Der ⓘ-Knopf soll die Zeile nicht höher machen. */
  .stat .with-info {
    height: 18px;
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .reminders {
    display: grid;
    gap: 8px;
    margin: 0 0 20px;
    padding: 0;
    list-style: none;
  }

  .reminders li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .reminders .muted {
    margin-left: 6px;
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

  .block-head.sub {
    margin-top: 18px;
  }

  .block-head h2 {
    font-size: var(--text-m);
  }

  .block-head .muted {
    font-size: var(--text-s);
  }

  .suggestions,
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .suggestions li {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 14px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }

  .icon {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .what {
    display: grid;
    gap: 2px;
    min-width: 0;
    text-align: left;
  }

  .what strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what .muted {
    font-size: var(--text-s);
  }

  .amount {
    display: grid;
    justify-items: end;
    gap: 2px;
    font-size: var(--text-m);
  }

  .amount .muted {
    font-size: var(--text-xs);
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

  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .badge {
    justify-self: start;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--ink-2);
    font-size: var(--text-xs);
    font-weight: 560;
  }

  .badge.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .badge.danger {
    background: var(--accent-soft);
    color: var(--danger);
  }

  .list li {
    border-top: 1px solid var(--line);
  }

  .row {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr) 150px 140px;
    align-items: center;
    gap: 14px;
    width: 100%;
    padding: 10px 4px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .row:hover {
    background: var(--surface-2);
  }

  .due {
    font-size: var(--text-s);
    text-align: right;
  }

  .ended .row {
    opacity: 0.7;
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

  .plans {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 12px;
    margin-top: 6px;
  }

  .plan {
    display: grid;
    gap: 8px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m, 10px);
    background: var(--surface);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .plan:hover {
    border-color: var(--line-strong, var(--ink-3));
  }

  .plan-top {
    display: grid;
    gap: 2px;
  }

  .plan-top .muted,
  .next {
    font-size: var(--text-s);
  }

  .progress {
    display: block;
    height: 8px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .progress span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }

  .plan-meta {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: var(--text-s);
    font-weight: 560;
  }

  .done-head {
    margin: 18px 0 4px;
    font-size: var(--text-s);
    color: var(--ink-2);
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

  .foot {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    font-size: var(--text-s);
  }

  @media (max-width: 900px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .row {
      grid-template-columns: 34px minmax(0, 1fr) auto;
    }

    .row .due {
      display: none;
    }
  }
</style>
