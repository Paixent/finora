<!-- Vertrag oder Abo anlegen, bearbeiten, beenden oder löschen. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { contractKindName, contractKinds, intervalName, intervals, noticeUnits, renewalOptions } from '$lib/commitments';
  import { t } from '$lib/i18n/index.svelte';
  import { formatDay, formatMoney, isoDate, ledger, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { Contract, ContractInput, ContractKind, Interval, NoticeUnit } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';
  import CategorySelect from '../ledger/CategorySelect.svelte';
  import Money from '../ledger/Money.svelte';

  let {
    open = $bindable(false),
    contract = null,
    preset = null,
    dismissKey = null,
    onsaved
  }: {
    open?: boolean;
    contract?: Contract | null;
    /** Vorbelegung, z. B. aus einem erkannten Vorschlag */
    preset?: Partial<ContractInput> | null;
    /** Schlüssel des Vorschlags, der nach dem Speichern verschwinden soll */
    dismissKey?: string | null;
    onsaved?: () => void;
  } = $props();

  let name = $state('');
  let kind = $state<ContractKind>('contract');
  let direction = $state<'out' | 'in'>('out');
  let amountText = $state('');
  let interval = $state<Interval>('monthly');
  let accountId = $state('');
  let categoryId = $state('');
  let pattern = $state('');
  let nextDate = $state('');
  let termEnd = $state('');
  let noticeValue = $state<number | null>(null);
  let noticeUnit = $state<NoticeUnit>('months');
  let renewal = $state(0);
  let ended = $state(false);
  let endedAt = $state('');
  let note = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  $effect(() => {
    if (open) untrack(fill);
  });

  function fill() {
    const c: Partial<ContractInput> = contract ?? preset ?? {};
    error = null;
    confirmDelete = false;
    name = c.name ?? '';
    const amount = c.amount ?? 0;
    direction = amount > 0 ? 'in' : 'out';
    kind = c.kind ?? (amount > 0 ? 'income' : 'contract');
    amountText = amount ? moneyInput(Math.abs(amount)) : '';
    interval = c.interval ?? 'monthly';
    accountId = c.accountId ?? '';
    categoryId = c.categoryId ?? '';
    pattern = c.matchPattern ?? '';
    nextDate = c.nextDate ?? '';
    termEnd = c.termEnd ?? '';
    noticeValue = c.noticeValue ?? null;
    noticeUnit = c.noticeUnit ?? 'months';
    renewal = c.renewalMonths ?? 0;
    endedAt = c.endedAt ?? '';
    ended = !!c.endedAt;
    note = c.note ?? '';
  }

  // Einnahmen sind meist „Einnahme“, Ausgaben nie.
  function setDirection(d: 'out' | 'in') {
    direction = d;
    if (d === 'in' && kind !== 'other') kind = 'income';
    if (d === 'out' && kind === 'income') kind = 'contract';
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    const parsed = parseMoney(amountText);
    if (!parsed) {
      error = t('errors.invalid.amount');
      return;
    }
    const notice = noticeValue === null || noticeValue === undefined || Number.isNaN(noticeValue) ? null : Number(noticeValue);
    if (notice !== null && (!Number.isInteger(notice) || notice < 0)) {
      error = t('errors.invalid.notice');
      return;
    }
    busy = true;
    try {
      await api.saveContract(
        {
          id: contract?.id ?? null,
          name,
          kind,
          amount: direction === 'out' ? -Math.abs(parsed) : Math.abs(parsed),
          interval,
          accountId: accountId || null,
          categoryId: categoryId || null,
          matchPattern: pattern || null,
          nextDate: nextDate || null,
          termEnd: termEnd || null,
          noticeValue: notice,
          noticeUnit: notice ? noticeUnit : null,
          renewalMonths: renewal || null,
          endedAt: ended ? endedAt || isoDate(new Date()) : null,
          note: note || null
        },
        contract ? null : dismissKey
      );
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!contract) return;
    busy = true;
    try {
      await api.deleteContract(contract.id);
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  const accounts = $derived(ledger.accounts.filter((a) => !a.archived || a.id === accountId));
</script>

<Dialog bind:open title={contract ? t('contracts.edit') : t('contracts.add')} wide>
  <form id="contract-form" onsubmit={save}>
    {#if contract?.lastDate}
      <p class="facts">
        {t('contracts.lastPayment', { date: formatDay(contract.lastDate) })}
        <Money cents={contract.lastAmount ?? 0} />
        · {t('contracts.payments', { count: contract.payments })}
        {#if contract.previousAmount !== null}{' · '}<span class="warn">{t('contracts.priceChanged', { from: formatMoney(Math.abs(contract.previousAmount)) })}</span>
        {/if}
      </p>
    {/if}
    <div class="grid">
      <label class="field">
        <span>{t('contracts.field.name')}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input type="text" bind:value={name} required maxlength="80" placeholder={t('contracts.placeholder.name')} autofocus={!contract} />
      </label>
      <label class="field">
        <span>{t('contracts.field.kind')}</span>
        <select bind:value={kind}>
          {#each contractKinds as k}<option value={k}>{contractKindName(k)}</option>{/each}
        </select>
      </label>
    </div>
    <div class="grid three">
      <div class="field">
        <span id="c-dir">{t('tx.field.direction')}</span>
        <div class="segmented" role="radiogroup" aria-labelledby="c-dir">
          <button type="button" role="radio" aria-checked={direction === 'out'} class:active={direction === 'out'} onclick={() => setDirection('out')}>
            {t('tx.direction.out')}
          </button>
          <button type="button" role="radio" aria-checked={direction === 'in'} class:active={direction === 'in'} onclick={() => setDirection('in')}>
            {t('tx.direction.in')}
          </button>
        </div>
      </div>
      <label class="field">
        <span>{t('contracts.field.amount')}</span>
        <input type="text" inputmode="decimal" placeholder="0,00" bind:value={amountText} required />
      </label>
      <label class="field">
        <span>{t('contracts.field.interval')}</span>
        <select bind:value={interval}>
          {#each intervals as i}<option value={i}>{intervalName(i)}</option>{/each}
        </select>
      </label>
    </div>
    <div class="grid">
      <label class="field">
        <span>{t('contracts.field.account')}</span>
        <select bind:value={accountId}>
          <option value="">{t('contracts.noAccount')}</option>
          {#each accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>{t('contracts.field.category')}</span>
        <CategorySelect bind:value={categoryId} />
      </label>
    </div>
    <div class="grid">
      <div class="field">
        <span class="with-info">
          <label for="c-pattern">{t('contracts.field.pattern')}</label>
          <InfoTip topic={t('contracts.field.pattern')} text={t('contracts.field.pattern.info')} />
        </span>
        <input id="c-pattern" type="text" bind:value={pattern} maxlength="80" placeholder={t('contracts.placeholder.pattern')} spellcheck="false" />
      </div>
      <div class="field">
        <span class="with-info">
          <label for="c-next">{t('contracts.field.nextDate')}</label>
          <InfoTip topic={t('contracts.field.nextDate')} text={t('contracts.field.nextDate.info')} />
        </span>
        <input id="c-next" type="date" bind:value={nextDate} />
      </div>
    </div>

    <fieldset>
      <legend class="with-info">
        {t('contracts.section.term')}
        <InfoTip topic={t('contracts.section.term')} text={t('contracts.section.term.info')} />
      </legend>
      <div class="grid three">
        <label class="field">
          <span>{t('contracts.field.termEnd')}</span>
          <input type="date" bind:value={termEnd} />
        </label>
        <div class="field">
          <span id="c-notice">{t('contracts.field.notice')}</span>
          <div class="pair" role="group" aria-labelledby="c-notice">
            <input type="number" min="0" max="730" step="1" inputmode="numeric" bind:value={noticeValue} placeholder="3" aria-label={t('contracts.field.notice')} />
            <select bind:value={noticeUnit} aria-label={t('contracts.field.noticeUnit')}>
              {#each noticeUnits as u}<option value={u}>{t(`contracts.notice.${u}`)}</option>{/each}
            </select>
          </div>
        </div>
        <label class="field">
          <span>{t('contracts.field.renewal')}</span>
          <select bind:value={renewal}>
            {#each renewalOptions as m}
              <option value={m}>{m ? t('contracts.renewal.months', { count: m }) : t('contracts.renewal.none')}</option>
            {/each}
          </select>
        </label>
      </div>
      {#if contract?.cancelBy}
        <p class="muted small">{t('contracts.cancelByInfo', { date: formatDay(contract.cancelBy), end: formatDay(contract.currentTermEnd) })}</p>
      {/if}
    </fieldset>

    <div class="grid">
      <label class="check">
        <input type="checkbox" bind:checked={ended} />
        <span>{t('contracts.field.ended')}</span>
      </label>
      {#if ended}
        <label class="field">
          <span>{t('contracts.field.endedAt')}</span>
          <input type="date" bind:value={endedAt} />
        </label>
      {/if}
    </div>
    <label class="field">
      <span>{t('contracts.field.note')}</span>
      <textarea rows="2" bind:value={note} maxlength="500"></textarea>
    </label>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if contract}
      {#if confirmDelete}
        <span class="confirm">{t('contracts.delete.confirm')}</span>
        <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
        <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
      {:else}
        <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
      {/if}
    {/if}
    {#if !confirmDelete}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="submit" form="contract-form" disabled={busy}>{t('common.save')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
  }

  .facts {
    padding: 10px 12px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .warn {
    color: var(--warn);
    font-weight: 560;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    align-items: end;
  }

  .grid.three {
    grid-template-columns: 1fr 1fr 1fr;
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

  .pair {
    display: grid;
    grid-template-columns: 70px 1fr;
    gap: 6px;
  }

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  fieldset {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 12px 14px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
  }

  legend {
    padding: 0 6px;
    font-size: var(--text-s);
    font-weight: 600;
  }

  .small {
    font-size: var(--text-xs);
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-s);
    min-height: 38px;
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

  .left {
    margin-right: auto;
    color: var(--danger);
  }

  .confirm {
    margin-right: auto;
    max-width: 52%;
    font-size: var(--text-s);
    color: var(--danger);
  }

  @media (max-width: 640px) {
    .grid,
    .grid.three {
      grid-template-columns: 1fr;
    }
  }
</style>
