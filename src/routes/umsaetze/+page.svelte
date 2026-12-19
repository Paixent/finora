<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import {
    accountName,
    categoryColor,
    currentMonth,
    dayHeading,
    isoDate,
    ledger,
    monthRange,
    refreshCategories
  } from '$lib/ledger.svelte';
  import type { Direction, Transaction, TxFilter } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import CategoryPill from '$lib/components/ledger/CategoryPill.svelte';
  import CategorySelect from '$lib/components/ledger/CategorySelect.svelte';
  import Money from '$lib/components/ledger/Money.svelte';
  import TransactionDialog from '$lib/components/ledger/TransactionDialog.svelte';
  import AiDialog from '$lib/components/ai/AiDialog.svelte';
  import { aiReady } from '$lib/ai.svelte';

  const PAGE = 200;
  type Period = 'month' | 'last_month' | 'year' | 'all' | 'custom';

  const params = new URLSearchParams(location.search);
  let accountId = $state(params.get('konto') ?? '');
  let categoryId = $state(params.get('kategorie') ?? '');
  let importId = $state(params.get('import') ?? '');
  // ?von=2026-11-01&bis=2026-11-30 öffnet einen festen Zeitraum (Links von der Übersicht).
  const fixedFrom = params.get('von') ?? '';
  const fixedTo = params.get('bis') ?? '';
  let from = $state(fixedFrom);
  let to = $state(fixedTo);
  let period = $state<Period>(
    fixedFrom || fixedTo
      ? 'custom'
      : ((params.get('zeitraum') as Period) ?? (params.get('kategorie') || params.get('import') ? 'all' : 'month'))
  );
  let direction = $state<Direction | ''>((params.get('richtung') as Direction | null) ?? '');
  let search = $state(params.get('suche') ?? '');

  let items = $state<Transaction[]>([]);
  let total = $state(0);
  let income = $state(0);
  let expense = $state(0);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let selected = $state<Set<string>>(new Set());
  let bulkCategory = $state('');

  let dialogOpen = $state(false);
  let aiOpen = $state(false);
  let current = $state<Transaction | null>(null);

  const range = $derived.by(() => {
    switch (period) {
      case 'month':
        return monthRange(currentMonth());
      case 'last_month':
        return monthRange(currentMonth(-1));
      case 'year': {
        const y = new Date().getFullYear();
        return { from: `${y}-01-01`, to: `${y}-12-31` };
      }
      case 'custom':
        return { from, to };
      default:
        return { from: '', to: '' };
    }
  });

  const filter = $derived<TxFilter>({
    accountId: accountId || null,
    categoryId: categoryId || null,
    importId: importId || null,
    search: search.trim() || null,
    from: range.from || null,
    to: range.to || null,
    direction: direction || null
  });

  const filtered = $derived(!!(accountId || categoryId || importId || direction || search || period !== 'month'));

  async function load(append = false) {
    loading = true;
    error = null;
    try {
      const p = await api.transactions({ ...filter, limit: PAGE, offset: append ? items.length : 0 });
      items = append ? [...items, ...p.items] : p.items;
      total = p.total;
      income = p.income;
      expense = p.expense;
      if (!append) selected = new Set();
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    void filter;
    clearTimeout(timer);
    timer = setTimeout(() => load(), 150);
    return () => clearTimeout(timer);
  });

  /** Buchungen nach Tag gruppiert. */
  const days = $derived.by(() => {
    const out: { date: string; items: Transaction[] }[] = [];
    for (const tx of items) {
      const last = out.at(-1);
      if (last?.date === tx.bookingDate) last.items.push(tx);
      else out.push({ date: tx.bookingDate, items: [tx] });
    }
    return out;
  });

  function openTx(tx: Transaction | null) {
    current = tx;
    dialogOpen = true;
  }

  function toggle(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  function toggleAll() {
    selected = selected.size === items.length ? new Set() : new Set(items.map((i) => i.id));
  }

  async function applyBulk() {
    try {
      await api.setCategory([...selected], bulkCategory || null);
      await refreshCategories();
      bulkCategory = '';
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  function reset() {
    accountId = '';
    categoryId = '';
    importId = '';
    period = 'month';
    direction = '';
    search = '';
  }

  const multiAccount = $derived(ledger.accounts.length > 1 && !accountId);
</script>

<header class="head">
  <div>
    <h1>{t('tx.title')}</h1>
    <p class="muted">{t('tx.count', { count: total })}</p>
  </div>
  <div class="actions">
    {#if aiReady() && ledger.accounts.length}
      <button class="btn" onclick={() => (aiOpen = true)}><Icon name="wand" size={16} />{t('ai.action')}</button>
    {/if}
    <a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
    <button class="btn primary" onclick={() => openTx(null)} disabled={!ledger.accounts.length}>
      <Icon name="plus" size={16} />{t('tx.add')}
    </button>
  </div>
</header>

{#if !ledger.accounts.length}
  <div class="empty-state">
    <h2>{t('tx.noAccounts.title')}</h2>
    <p class="muted">{t('tx.noAccounts.text')}</p>
    <div class="actions">
      <a class="btn primary" href="/konten?neu=1"><Icon name="plus" size={16} />{t('accounts.add')}</a>
      <a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
    </div>
  </div>
{:else}
  <div class="filters" role="search">
    <label class="grow">
      <span>{t('tx.filter.search')}</span>
      <input type="search" bind:value={search} placeholder={t('tx.filter.searchHint')} />
    </label>
    <label>
      <span>{t('tx.filter.account')}</span>
      <select bind:value={accountId}>
        <option value="">{t('tx.filter.allAccounts')}</option>
        {#each ledger.accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
      </select>
    </label>
    <label>
      <span>{t('tx.filter.category')}</span>
      <CategorySelect
        bind:value={categoryId}
        extra={[{ value: '', label: t('tx.filter.allCategories') }]}
        noneLabel={t('category.none')}
      />
    </label>
    <label>
      <span>{t('tx.filter.period')}</span>
      <select bind:value={period}>
        {#each ['month', 'last_month', 'year', 'all', 'custom'] as p}
          <option value={p}>{t(`tx.period.${p}`)}</option>
        {/each}
      </select>
    </label>
    {#if period === 'custom'}
      <label>
        <span>{t('tx.filter.from')}</span>
        <input type="date" bind:value={from} max={to || undefined} />
      </label>
      <label>
        <span>{t('tx.filter.to')}</span>
        <input type="date" bind:value={to} min={from || undefined} />
      </label>
    {/if}
    <label>
      <span>{t('tx.filter.direction')}</span>
      <select bind:value={direction}>
        <option value="">{t('tx.filter.both')}</option>
        <option value="in">{t('tx.direction.inPlural')}</option>
        <option value="out">{t('tx.direction.outPlural')}</option>
      </select>
    </label>
    {#if filtered}
      <button class="btn ghost reset" onclick={reset}>{t('tx.filter.reset')}</button>
    {/if}
  </div>

  {#if importId}
    <p class="notice">{t('tx.filter.importOnly')} <button class="link-btn" onclick={() => (importId = '')}>{t('tx.filter.showAll')}</button></p>
  {/if}

  <div class="sums" aria-live="polite">
    <div><span>{t('tx.sum.income')}</span><Money cents={income} /></div>
    <div><span>{t('tx.sum.expense')}</span><Money cents={expense} /></div>
    <div><span>{t('tx.sum.net')}</span><Money cents={income + expense} strong /></div>
  </div>

  {#if error}<p class="notice error" role="alert">{error}</p>{/if}

  {#if selected.size}
    <div class="bulk" role="region" aria-label={t('tx.bulk.label')}>
      <span>{t('tx.bulk.selected', { count: selected.size })}</span>
      <CategorySelect bind:value={bulkCategory} compact />
      <button class="btn primary small" onclick={applyBulk}>{t('tx.bulk.apply')}</button>
      <button class="btn ghost small" onclick={() => (selected = new Set())}>{t('common.cancel')}</button>
    </div>
  {/if}

  {#if items.length === 0 && !loading}
    <p class="empty muted">{filtered ? t('tx.emptyFiltered') : t('tx.empty')}</p>
  {:else}
    <div class="list" aria-busy={loading}>
      <div class="list-head">
        <input
          type="checkbox"
          aria-label={t('tx.bulk.all')}
          checked={selected.size > 0 && selected.size === items.length}
          indeterminate={selected.size > 0 && selected.size < items.length}
          onchange={toggleAll}
        />
        <span>{t('tx.col.what')}</span>
        <span>{t('tx.col.category')}</span>
        <span class="right">{t('tx.col.amount')}</span>
      </div>
      {#each days as day (day.date)}
        <h3 class="day">{dayHeading(day.date)}</h3>
        {#each day.items as tx (tx.id)}
          <div class="row" class:checked={selected.has(tx.id)}>
            <input type="checkbox" aria-label={t('tx.bulk.row')} checked={selected.has(tx.id)} onchange={() => toggle(tx.id)} />
            <button class="main" onclick={() => openTx(tx)}>
              <span class="bar" style:background={categoryColor(tx.categoryId)}></span>
              <span class="text">
                <span class="who">{tx.counterparty ?? tx.bookingText ?? t('tx.unknown')}</span>
                <span class="what">
                  {#if multiAccount}<span class="acc">{accountName(tx.accountId)}</span>{/if}
                  {tx.purpose ?? tx.note ?? ''}
                </span>
              </span>
            </button>
            <span class="cat"><CategoryPill id={tx.categoryId} ai={tx.categorySource === 'ai'} /></span>
            <span class="amount"><Money cents={tx.amount} currency={tx.currency} /></span>
          </div>
        {/each}
      {/each}
    </div>
    <div class="foot">
      <span class="muted">{t('tx.shown', { shown: items.length, total })}</span>
      {#if items.length < total}
        <button class="btn" disabled={loading} onclick={() => load(true)}>{t('tx.more')}</button>
      {/if}
    </div>
  {/if}
{/if}

<TransactionDialog bind:open={dialogOpen} tx={current} defaultAccountId={accountId || null} onchanged={() => load()} />
<AiDialog bind:open={aiOpen} onapplied={() => load()} />

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 22px;
  }

  .head p {
    margin-top: 4px;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .empty-state {
    display: grid;
    justify-items: start;
    gap: 10px;
    padding: 36px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .empty-state .actions {
    margin-top: 8px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
    padding: 14px;
    margin-bottom: 14px;
    border-radius: var(--radius-m);
    background: var(--surface);
    border: 1px solid var(--line);
  }

  .filters label {
    display: grid;
    gap: 4px;
    font-size: var(--text-xs);
    color: var(--ink-2);
    font-weight: 560;
  }

  .filters .grow {
    flex: 1;
    min-width: 180px;
  }

  .filters :global(input),
  .filters :global(select) {
    height: 34px;
    font-size: var(--text-s);
    max-width: 220px;
  }

  .filters .grow input {
    max-width: none;
    width: 100%;
  }

  .reset {
    height: 34px;
  }

  .notice {
    margin-bottom: 14px;
  }

  .sums {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 1px;
    margin-bottom: 18px;
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--line);
    overflow: hidden;
  }

  .sums div {
    display: grid;
    gap: 2px;
    padding: 12px 16px;
    background: var(--surface);
    font-size: var(--text-l);
  }

  .sums span:first-child {
    font-size: var(--text-xs);
    color: var(--ink-3);
    font-weight: 560;
  }

  .bulk {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    margin-bottom: 12px;
    border-radius: var(--radius-m);
    background: var(--accent-soft);
    font-size: var(--text-s);
    font-weight: 560;
  }

  .bulk :global(select) {
    max-width: 260px;
  }

  .small {
    height: 32px;
    padding: 0 12px;
  }

  .empty {
    padding: 40px 0;
  }

  .list {
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--surface);
    overflow: hidden;
  }

  .list[aria-busy='true'] {
    opacity: 0.7;
  }

  .list-head,
  .row {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr) minmax(120px, 200px) 120px;
    align-items: center;
    gap: 10px;
    padding: 0 14px 0 12px;
  }

  .list-head {
    height: 36px;
    font-size: var(--text-xs);
    color: var(--ink-3);
    font-weight: 560;
    border-bottom: 1px solid var(--line-strong);
  }

  .right {
    text-align: right;
  }

  input[type='checkbox'] {
    width: 16px;
    height: 16px;
    margin: 0 0 0 4px;
    accent-color: var(--accent);
  }

  .day {
    margin: 0;
    padding: 14px 14px 6px 58px;
    font-size: var(--text-xs);
    font-weight: 650;
    color: var(--ink-3);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .row {
    min-height: 54px;
    border-top: 1px solid var(--line);
  }

  .day + .row {
    border-top: 0;
  }

  .row:hover,
  .row.checked {
    background: var(--surface-2);
  }

  .main {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    height: 100%;
    padding: 8px 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .bar {
    flex: none;
    width: 4px;
    height: 30px;
    border-radius: 2px;
  }

  .text {
    display: grid;
    min-width: 0;
  }

  .who {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what {
    font-size: var(--text-s);
    color: var(--ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .acc {
    display: inline-block;
    margin-right: 6px;
    padding: 0 6px;
    border-radius: 4px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--text-xs);
    color: var(--ink-2);
  }

  .cat {
    min-width: 0;
  }

  .amount {
    text-align: right;
    font-weight: 600;
  }

  .foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 16px;
    font-size: var(--text-s);
  }
</style>
