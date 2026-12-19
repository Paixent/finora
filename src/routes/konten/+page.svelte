<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { formatDay, formatIban, ledger } from '$lib/ledger.svelte';
  import type { Account } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import AccountDialog from '$lib/components/ledger/AccountDialog.svelte';
  import Money from '$lib/components/ledger/Money.svelte';

  let dialogOpen = $state(false);
  let current = $state<Account | null>(null);

  const active = $derived(ledger.accounts.filter((a) => !a.archived));
  const archived = $derived(ledger.accounts.filter((a) => a.archived));
  const total = $derived(active.reduce((sum, a) => sum + (a.currency === 'EUR' ? a.balance : 0), 0));

  function edit(a: Account | null) {
    current = a;
    dialogOpen = true;
  }

  onMount(() => {
    if (new URLSearchParams(location.search).get('neu')) edit(null);
  });

  const kindIcon: Record<string, string> = {
    giro: 'bank',
    savings: 'bank',
    credit_card: 'wallet',
    cash: 'wallet',
    paypal: 'wallet',
    depot: 'bank',
    other: 'wallet'
  };
</script>

<header class="head">
  <div>
    <h1>{t('accounts.title')}</h1>
    {#if active.length}
      <p class="total">
        <span class="muted">{t('accounts.total')}</span>
        <Money cents={total} sign={false} strong />
      </p>
    {/if}
  </div>
  <div class="actions">
    <a class="btn" href="/import"><Icon name="upload" size={16} />{t('tx.import')}</a>
    <button class="btn primary" onclick={() => edit(null)}><Icon name="plus" size={16} />{t('accounts.add')}</button>
  </div>
</header>

{#if !ledger.accounts.length}
  <section class="ledger-empty">
    <div class="lines" aria-hidden="true">{#each Array(4) as _}<span></span>{/each}</div>
    <div class="empty">
      <h2>{t('accounts.empty.title')}</h2>
      <p>{t('accounts.empty.text')}</p>
      <div class="actions">
        <button class="btn primary" onclick={() => edit(null)}><Icon name="plus" size={16} />{t('accounts.add')}</button>
        <a class="btn" href="/import"><Icon name="upload" size={16} />{t('accounts.empty.import')}</a>
      </div>
    </div>
  </section>
{:else}
  <div class="cards">
    {#each active as a (a.id)}
      <article class="card">
        <div class="top">
          <span class="icon"><Icon name={kindIcon[a.kind]} size={18} /></span>
          <div class="title">
            <h2>{a.name}</h2>
            <p class="muted">{t(`accounts.kind.${a.kind}`)}{a.institution ? ` · ${a.institution}` : ''}</p>
          </div>
          <button class="icon-btn" aria-label={t('accounts.editNamed', { name: a.name })} onclick={() => edit(a)}>
            <Icon name="edit" size={16} />
          </button>
        </div>
        <p class="balance"><Money cents={a.balance} currency={a.currency} sign={false} /></p>
        {#if a.iban}<p class="iban">{formatIban(a.iban)}</p>{/if}
        <div class="bottom">
          <span class="muted">
            {a.transactionCount
              ? t('accounts.meta', { count: a.transactionCount, date: formatDay(a.lastBooking) })
              : t('accounts.metaEmpty')}
          </span>
          <a href={`/umsaetze?konto=${a.id}&zeitraum=all`}>{t('accounts.showTx')} <Icon name="arrow" size={14} /></a>
        </div>
      </article>
    {/each}
  </div>

  {#if archived.length}
    <h2 class="sub">{t('accounts.archived')}</h2>
    <ul class="archived">
      {#each archived as a (a.id)}
        <li>
          <button class="link-btn" onclick={() => edit(a)}>{a.name}</button>
          <Money cents={a.balance} currency={a.currency} sign={false} />
        </li>
      {/each}
    </ul>
  {/if}

  <p class="hint muted"><Icon name="info" size={15} /> {t('accounts.fintsHint')}</p>
{/if}

<AccountDialog bind:open={dialogOpen} account={current} />

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 26px;
  }

  .total {
    display: flex;
    gap: 10px;
    align-items: baseline;
    margin-top: 6px;
    font-size: var(--text-l);
  }

  .total .muted {
    font-size: var(--text-s);
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 14px;
  }

  .card {
    display: grid;
    gap: 10px;
    padding: 18px 18px 14px;
    border-radius: var(--radius-l);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  .title h2 {
    font-size: var(--text-m);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title p {
    font-size: var(--text-xs);
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .icon-btn:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .balance {
    font-size: var(--text-2xl);
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .iban {
    font-size: var(--text-s);
    color: var(--ink-2);
    font-family: ui-monospace, 'SF Mono', Consolas, monospace;
    letter-spacing: 0.02em;
  }

  .bottom {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .bottom a {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 560;
    text-decoration: none;
    white-space: nowrap;
  }

  .sub {
    margin: 32px 0 8px;
    font-size: var(--text-m);
  }

  .archived {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .archived li {
    display: flex;
    justify-content: space-between;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }

  .hint {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 28px;
    font-size: var(--text-s);
  }

  /* Leere Kontoauszugs-Zeilen wie auf der Übersicht */
  .ledger-empty {
    position: relative;
    border-radius: var(--radius-l);
    border: 1px solid var(--line);
    background: var(--surface);
    overflow: hidden;
  }

  .lines {
    display: grid;
  }

  .lines span {
    height: 52px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(
      to right,
      transparent 0 120px,
      var(--line) 120px 121px,
      transparent 121px calc(100% - 140px),
      var(--line) calc(100% - 140px) calc(100% - 139px),
      transparent calc(100% - 139px)
    );
  }

  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    align-content: center;
    justify-items: start;
    gap: 8px;
    padding: 0 36px;
    background: linear-gradient(to right, var(--surface) 0 60%, color-mix(in srgb, var(--surface) 60%, transparent));
  }

  .empty p {
    max-width: 52ch;
    color: var(--ink-2);
  }

  .empty .actions {
    margin-top: 8px;
  }
</style>
