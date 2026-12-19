<!--
  Buchung ansehen und bearbeiten. Importierte Buchungen: nur Kategorie und Notiz.
  Von Hand angelegte (z. B. Bargeld): alle Felder. Nach einer neuen Kategorie
  schlägt Finora eine Regel für künftige Buchungen vor („lernt aus Korrekturen“).
-->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import {
    accountName,
    categoryPath,
    formatDay,
    formatIban,
    isoDate,
    ledger,
    moneyInput,
    parseMoney,
    refreshAccounts,
    refreshCategories
  } from '$lib/ledger.svelte';
  import type { Transaction } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';
  import CategorySelect from './CategorySelect.svelte';
  import Money from './Money.svelte';

  let {
    open = $bindable(false),
    tx = null,
    defaultAccountId = null,
    onchanged
  }: {
    open?: boolean;
    tx?: Transaction | null;
    defaultAccountId?: string | null;
    onchanged?: () => void;
  } = $props();

  const manual = $derived(!tx || tx.source === 'manual');

  let accountId = $state('');
  let date = $state('');
  let amountText = $state('');
  let direction = $state<'out' | 'in'>('out');
  let counterparty = $state('');
  let purpose = $state('');
  let categoryId = $state('');
  let note = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);
  /** Nach dem Speichern: Vorschlag für eine Regel */
  let suggest = $state<{ pattern: string; categoryId: string; direction: 'in' | 'out' } | null>(null);
  let ruleDone = $state<string | null>(null);

  // Formular beim Öffnen füllen.
  $effect(() => {
    if (!open) return;
    error = null;
    confirmDelete = false;
    suggest = null;
    ruleDone = null;
    const usable = ledger.accounts.filter((a) => !a.archived);
    accountId = tx?.accountId ?? defaultAccountId ?? usable.find((a) => a.kind === 'cash')?.id ?? usable[0]?.id ?? '';
    date = tx?.bookingDate ?? isoDate(new Date());
    amountText = tx ? moneyInput(Math.abs(tx.amount)) : '';
    direction = tx && tx.amount > 0 ? 'in' : 'out';
    counterparty = tx?.counterparty ?? '';
    purpose = tx?.purpose ?? '';
    categoryId = tx?.categoryId ?? '';
    note = tx?.note ?? '';
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    let amount = tx?.amount ?? 0;
    if (manual) {
      const parsed = parseMoney(amountText);
      if (parsed === null || parsed === 0) {
        error = t('errors.invalid.amount');
        return;
      }
      amount = direction === 'out' ? -Math.abs(parsed) : Math.abs(parsed);
    }
    busy = true;
    try {
      const before = tx?.categoryId ?? null;
      const saved = await api.saveTransaction({
        id: tx?.id ?? null,
        accountId,
        bookingDate: date,
        amount,
        counterparty,
        purpose,
        categoryId: categoryId || null,
        note
      });
      await Promise.all([refreshAccounts(), refreshCategories()]);
      onchanged?.();
      const cp = saved.counterparty?.trim();
      if (tx && categoryId && categoryId !== before && cp) {
        suggest = { pattern: cp, categoryId, direction: saved.amount < 0 ? 'out' : 'in' };
      } else {
        open = false;
      }
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function createRule() {
    if (!suggest) return;
    busy = true;
    error = null;
    try {
      await api.saveRule({
        categoryId: suggest.categoryId,
        field: 'counterparty',
        operator: 'contains',
        pattern: suggest.pattern,
        direction: suggest.direction
      });
      const changed = await api.applyRules();
      await refreshCategories();
      onchanged?.();
      ruleDone = t('tx.rule.done', { count: changed });
      suggest = null;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!tx) return;
    busy = true;
    try {
      await api.deleteTransaction(tx.id);
      await refreshAccounts();
      onchanged?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  const details = $derived.by(() => {
    if (!tx || manual) return [] as [string, string][];
    const rows: [string, string | null][] = [
      ['tx.field.account', accountName(tx.accountId)],
      ['tx.field.bookingDate', formatDay(tx.bookingDate, 'long')],
      ['tx.field.valueDate', tx.valueDate && tx.valueDate !== tx.bookingDate ? formatDay(tx.valueDate, 'long') : null],
      ['tx.field.counterparty', tx.counterparty],
      ['tx.field.iban', tx.counterpartyIban ? formatIban(tx.counterpartyIban) : null],
      ['tx.field.bic', tx.counterpartyBic],
      ['tx.field.purpose', tx.purpose],
      ['tx.field.bookingText', tx.bookingText],
      ['tx.field.creditorId', tx.creditorId],
      ['tx.field.mandateRef', tx.mandateRef],
      ['tx.field.endToEnd', tx.endToEndRef],
      ['tx.field.source', t(`tx.source.${tx.source}`)]
    ];
    return rows.filter((r): r is [string, string] => !!r[1]);
  });
</script>

<Dialog bind:open title={tx ? (manual ? t('tx.edit') : t('tx.details')) : t('tx.new')} wide={!manual}>
  {#if suggest}
    <div class="suggest">
      <p><strong>{t('tx.rule.title')}</strong></p>
      <p class="muted">{t('tx.rule.text', { category: categoryPath(suggest.categoryId) })}</p>
      <label class="field">
        <span>{t('tx.rule.pattern')}</span>
        <input type="text" bind:value={suggest.pattern} />
      </label>
      {#if error}<p class="notice error" role="alert">{error}</p>{/if}
      <div class="actions">
        <button class="btn" type="button" onclick={() => (open = false)}>{t('tx.rule.skip')}</button>
        <button class="btn primary" type="button" disabled={busy || !suggest.pattern.trim()} onclick={createRule}>
          {t('tx.rule.create')}
        </button>
      </div>
    </div>
  {:else if ruleDone}
    <p class="notice">{ruleDone}</p>
    <div class="actions">
      <button class="btn primary" type="button" onclick={() => (open = false)}>{t('common.done')}</button>
    </div>
  {:else}
    <form id="tx-form" onsubmit={save}>
      {#if tx && !manual}
        <div class="hero">
          <span class="who">{tx.counterparty ?? tx.bookingText ?? '–'}</span>
          <Money cents={tx.amount} currency={tx.currency} strong />
        </div>
        <dl>
          {#each details as [label, value]}
            <dt>{t(label)}</dt>
            <dd>{value}</dd>
          {/each}
        </dl>
      {:else}
        <div class="grid">
          <label class="field">
            <span>{t('tx.field.account')}</span>
            <select bind:value={accountId} required>
              {#each ledger.accounts.filter((a) => !a.archived || a.id === accountId) as a (a.id)}
                <option value={a.id}>{a.name}</option>
              {/each}
            </select>
          </label>
          <label class="field">
            <span>{t('tx.field.bookingDate')}</span>
            <input type="date" bind:value={date} required />
          </label>
        </div>
        <div class="grid amount">
          <div class="field">
            <span id="dir-label">{t('tx.field.direction')}</span>
            <div class="segmented" role="radiogroup" aria-labelledby="dir-label">
              <button type="button" role="radio" aria-checked={direction === 'out'} class:active={direction === 'out'} onclick={() => (direction = 'out')}>
                {t('tx.direction.out')}
              </button>
              <button type="button" role="radio" aria-checked={direction === 'in'} class:active={direction === 'in'} onclick={() => (direction = 'in')}>
                {t('tx.direction.in')}
              </button>
            </div>
          </div>
          <label class="field">
            <span>{t('tx.field.amount')}</span>
            <input type="text" inputmode="decimal" placeholder="0,00" bind:value={amountText} required />
          </label>
        </div>
        <label class="field">
          <span>{t('tx.field.counterparty')}</span>
          <input type="text" bind:value={counterparty} placeholder={t('tx.placeholder.counterparty')} />
        </label>
        <label class="field">
          <span>{t('tx.field.purpose')}</span>
          <input type="text" bind:value={purpose} />
        </label>
      {/if}

      <div class="field">
        <span class="with-info">
          <label for="tx-category">{t('tx.field.category')}</label>
          {#if tx?.categorySource === 'rule'}
            <InfoTip topic={t('tx.field.category')} text={t('tx.categoryByRule')} />
          {:else if tx?.categorySource === 'ai'}
            <InfoTip topic={t('tx.field.category')} text={t('tx.categoryByAi')} />
          {/if}
        </span>
        <CategorySelect id="tx-category" bind:value={categoryId} />
      </div>
      <label class="field">
        <span>{t('tx.field.note')}</span>
        <textarea rows="2" bind:value={note}></textarea>
      </label>
      {#if error}<p class="notice error" role="alert">{error}</p>{/if}
    </form>
  {/if}

  {#snippet footer()}
    {#if !suggest && !ruleDone}
      {#if tx}
        {#if confirmDelete}
          <span class="confirm">{t('tx.delete.confirm')}</span>
          <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
          <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
        {:else}
          <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
        {/if}
      {/if}
      {#if !confirmDelete}
        <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
        <button class="btn primary" type="submit" form="tx-form" disabled={busy || (!tx && !ledger.accounts.length)}>
          {t('common.save')}
        </button>
      {/if}
    {/if}
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .field {
    display: grid;
    gap: 5px;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input,
  .field select,
  .field textarea {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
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

  .hero {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 16px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-xl);
  }

  .who {
    font-weight: 650;
    font-size: var(--text-l);
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 18px;
    margin: 0;
    font-size: var(--text-s);
  }

  dt {
    color: var(--ink-3);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .suggest {
    display: grid;
    gap: 12px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }

  .left {
    margin-right: auto;
    color: var(--danger);
  }

  .confirm {
    margin-right: auto;
    font-size: var(--text-s);
    color: var(--danger);
  }
</style>
