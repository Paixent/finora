<!-- Ratenkauf, zinsfreie Ratenzahlung (BNPL) oder Kredit anlegen und bearbeiten. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { intervalName, intervals, planKindName, planKinds, stepDate } from '$lib/commitments';
  import { t } from '$lib/i18n/index.svelte';
  import { formatDay, formatMoney, isoDate, ledger, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { Interval, Plan, PlanKind } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';
  import CategorySelect from '../ledger/CategorySelect.svelte';

  let {
    open = $bindable(false),
    plan = null,
    onsaved
  }: { open?: boolean; plan?: Plan | null; onsaved?: () => void } = $props();

  let name = $state('');
  let kind = $state<PlanKind>('installment');
  let provider = $state('');
  let principalText = $state('');
  let installmentText = $state('');
  let countValue = $state<number | null>(null);
  let finalText = $state('');
  let firstDate = $state('');
  let interval = $state<Interval>('monthly');
  let accountId = $state('');
  let categoryId = $state('');
  let paidOff = $state(false);
  let paidOffAt = $state('');
  let note = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  $effect(() => {
    if (open) untrack(fill);
  });

  function fill() {
    error = null;
    confirmDelete = false;
    name = plan?.name ?? '';
    kind = plan?.kind ?? 'installment';
    provider = plan?.provider ?? '';
    principalText = plan?.principal ? moneyInput(plan.principal) : '';
    installmentText = plan ? moneyInput(plan.installment) : '';
    countValue = plan ? plan.count : null;
    finalText = plan?.finalAmount ? moneyInput(plan.finalAmount) : '';
    firstDate = plan?.firstDate ?? isoDate(new Date());
    interval = plan?.interval ?? 'monthly';
    accountId = plan?.accountId ?? '';
    categoryId = plan?.categoryId ?? '';
    paidOffAt = plan?.paidOffAt ?? '';
    paidOff = !!plan?.paidOffAt;
    note = plan?.note ?? '';
  }

  /** Vorlage „in 3 Raten“ wie bei Klarna oder PayPal. */
  function threeParts() {
    kind = 'bnpl';
    countValue = 3;
    interval = 'monthly';
    if (!provider) provider = 'Klarna';
  }

  const principal = $derived(parseMoney(principalText));
  const count = $derived(Number(countValue) || 0);
  // Ohne eingetragene Rate: Kaufpreis gleichmäßig verteilen (aufgerundet)
  const autoRate = $derived(principal && count ? Math.ceil(principal / count) : null);
  // Beim Aufteilen gleicht die letzte Rate den Rundungsrest aus (wie bei Klarna).
  const autoFinal = $derived.by(() => {
    if (installmentText.trim() || !principal || !autoRate || count < 2) return null;
    const rest = principal - autoRate * (count - 1);
    return rest > 0 && rest !== autoRate ? rest : null;
  });
  const installment = $derived(installmentText.trim() ? parseMoney(installmentText) : autoRate);
  const finalAmount = $derived(finalText.trim() ? parseMoney(finalText) : autoFinal);
  const total = $derived(installment && count ? installment * (count - 1) + (finalAmount ?? installment) : null);
  const interest = $derived(total !== null && principal ? total - principal : null);
  const lastDate = $derived(firstDate && count ? stepDate(firstDate, interval, count - 1) : null);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    if (principalText.trim() && !principal) {
      error = t('errors.invalid.principal');
      return;
    }
    if (finalText.trim() && !finalAmount) {
      error = t('errors.invalid.amount');
      return;
    }
    if (!installment || installment <= 0) {
      error = t('errors.invalid.installment');
      return;
    }
    if (!Number.isInteger(count) || count < 1) {
      error = t('errors.invalid.count');
      return;
    }
    busy = true;
    try {
      await api.savePlan({
        id: plan?.id ?? null,
        name,
        kind,
        provider: provider || null,
        principal: principal || null,
        installment,
        count,
        finalAmount: finalAmount || null,
        firstDate,
        interval,
        accountId: accountId || null,
        categoryId: categoryId || null,
        paidOffAt: paidOff ? paidOffAt || isoDate(new Date()) : null,
        note: note || null
      });
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!plan) return;
    busy = true;
    try {
      await api.deletePlan(plan.id);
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

<Dialog bind:open title={plan ? t('plans.edit') : t('plans.add')} wide>
  <form id="plan-form" onsubmit={save}>
    <div class="grid">
      <label class="field">
        <span>{t('plans.field.name')}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input type="text" bind:value={name} required maxlength="80" placeholder={t('plans.placeholder.name')} autofocus={!plan} />
      </label>
      <label class="field">
        <span>{t('plans.field.provider')}</span>
        <input type="text" bind:value={provider} maxlength="60" list="plan-providers" placeholder={t('plans.placeholder.provider')} />
        <datalist id="plan-providers">
          {#each ['Klarna', 'PayPal', 'Amazon', 'Santander', 'Targobank', 'easyCredit'] as p}<option value={p}></option>{/each}
        </datalist>
      </label>
    </div>
    <div class="kinds">
      <div class="segmented" role="radiogroup" aria-label={t('plans.field.kind')}>
        {#each planKinds as k}
          <button type="button" role="radio" aria-checked={kind === k} class:active={kind === k} onclick={() => (kind = k)}>{planKindName(k)}</button>
        {/each}
      </div>
      {#if !plan}
        <button type="button" class="link-btn" onclick={threeParts}>{t('plans.preset.three')}</button>
      {/if}
    </div>
    <div class="grid three">
      <div class="field">
        <span class="with-info">
          <label for="p-principal">{t('plans.field.principal')}</label>
          <InfoTip topic={t('plans.field.principal')} text={t('plans.field.principal.info')} />
        </span>
        <input id="p-principal" type="text" inputmode="decimal" placeholder="0,00" bind:value={principalText} />
      </div>
      <label class="field">
        <span>{t('plans.field.count')}</span>
        <input type="number" min="1" max="600" step="1" inputmode="numeric" bind:value={countValue} required />
      </label>
      <label class="field">
        <span>{t('plans.field.installment')}</span>
        <input type="text" inputmode="decimal" placeholder={autoRate ? moneyInput(autoRate) : '0,00'} bind:value={installmentText} />
      </label>
    </div>
    <div class="grid three">
      <label class="field">
        <span>{t('plans.field.firstDate')}</span>
        <input type="date" bind:value={firstDate} required />
      </label>
      <label class="field">
        <span>{t('plans.field.interval')}</span>
        <select bind:value={interval}>
          {#each intervals as i}<option value={i}>{intervalName(i)}</option>{/each}
        </select>
      </label>
      <div class="field">
        <span class="with-info">
          <label for="p-final">{t('plans.field.final')}</label>
          <InfoTip topic={t('plans.field.final')} text={t('plans.field.final.info')} />
        </span>
        <input id="p-final" type="text" inputmode="decimal" placeholder={autoFinal ? moneyInput(autoFinal) : t('plans.placeholder.final')} bind:value={finalText} />
      </div>
    </div>
    {#if total !== null && lastDate}
      <p class="summary">
        {t('plans.summary', { total: formatMoney(total), date: formatDay(lastDate) })}
        {#if interest !== null}{' · '}<span class:free={interest <= 0}>{interest > 0 ? t('plans.interest', { amount: formatMoney(interest) }) : t('plans.interestFree')}</span>
        {/if}
      </p>
    {/if}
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
      <label class="check">
        <input type="checkbox" bind:checked={paidOff} />
        <span>{t('plans.field.paidOff')}</span>
      </label>
      {#if paidOff}
        <label class="field">
          <span>{t('plans.field.paidOffAt')}</span>
          <input type="date" bind:value={paidOffAt} />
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
    {#if plan}
      {#if confirmDelete}
        <span class="confirm">{t('plans.delete.confirm')}</span>
        <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
        <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
      {:else}
        <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
      {/if}
    {/if}
    {#if !confirmDelete}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="submit" form="plan-form" disabled={busy}>{t('common.save')}</button>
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

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .kinds {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .segmented {
    display: flex;
    padding: 3px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }

  .segmented button {
    height: 30px;
    padding: 0 14px;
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

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .summary {
    padding: 10px 12px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: var(--text-s);
  }

  .free {
    color: var(--ok);
    font-weight: 560;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-s);
    min-height: 38px;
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
