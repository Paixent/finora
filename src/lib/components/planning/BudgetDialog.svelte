<!-- Budget für eine Ausgaben-Kategorie anlegen, ändern oder löschen. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { categoryName, childCategories, formatMoney, ledger, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { Budget, BudgetSuggestion } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    budget = null,
    preset = null,
    taken = [],
    onsaved
  }: {
    open?: boolean;
    budget?: Budget | null;
    /** Vorschlag, der übernommen werden soll */
    preset?: BudgetSuggestion | null;
    /** Kategorien, die schon ein Budget haben */
    taken?: string[];
    onsaved?: () => void;
  } = $props();

  let categoryId = $state('');
  let amountText = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  function fill() {
    error = null;
    categoryId = budget?.categoryId ?? preset?.categoryId ?? '';
    const cents = budget?.amount ?? preset?.amount ?? null;
    amountText = cents ? moneyInput(cents) : '';
  }

  $effect(() => {
    if (open) untrack(fill);
  });

  const tops = $derived(ledger.categories.filter((c) => !c.parentId && c.kind === 'expense'));
  const free = (id: string) => id === budget?.categoryId || !taken.includes(id);
  const average = $derived(budget?.categoryId === categoryId ? budget.average : preset?.categoryId === categoryId ? preset.average : 0);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const amount = parseMoney(amountText);
    if (!categoryId) {
      error = t('errors.invalid.category');
      return;
    }
    if (amount === null || amount === 0) {
      error = t('errors.invalid.amount');
      return;
    }
    busy = true;
    error = null;
    try {
      await api.saveBudget({ id: budget?.id ?? null, categoryId, amount: Math.abs(amount) });
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!budget) return;
    busy = true;
    try {
      await api.deleteBudget(budget.id);
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={budget ? t('budgets.edit') : t('budgets.add')}>
  <form id="budget-form" onsubmit={save}>
    <label class="field">
      <span>{t('budgets.field.category')}</span>
      <select bind:value={categoryId} required>
        <option value="" disabled>{t('budgets.chooseCategory')}</option>
        {#each tops as top (top.id)}
          {@const children = childCategories(top.id)}
          {#if children.length}
            <optgroup label={categoryName(top)}>
              <option value={top.id} disabled={!free(top.id)}>{t('budgets.wholeCategory', { name: categoryName(top) })}</option>
              {#each children as c (c.id)}<option value={c.id} disabled={!free(c.id)}>{categoryName(c)}</option>{/each}
            </optgroup>
          {:else}
            <option value={top.id} disabled={!free(top.id)}>{categoryName(top)}</option>
          {/if}
        {/each}
      </select>
    </label>
    <div class="field">
      <span class="with-info">
        <label for="budget-amount">{t('budgets.field.amount')}</label>
        <InfoTip topic={t('budgets.field.amount')} text={t('budgets.field.amount.info')} />
      </span>
      <div class="money">
        <input id="budget-amount" type="text" inputmode="decimal" bind:value={amountText} placeholder="300,00" required />
        <span class="muted">{t('budgets.perMonth')}</span>
      </div>
      {#if average > 0}
        <button type="button" class="link-btn hint" onclick={() => (amountText = moneyInput(average))}>
          {t('budgets.averageHint', { amount: formatMoney(average) })}
        </button>
      {/if}
    </div>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if budget}
      <button class="btn ghost left" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
    {/if}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form="budget-form" disabled={busy}>{t('common.save')}</button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
    min-width: min(420px, 80vw);
  }

  .field {
    display: grid;
    gap: 5px;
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

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .money {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .money input {
    max-width: 180px;
  }

  .money .muted {
    font-weight: 400;
  }

  .hint {
    justify-self: start;
    font-weight: 400;
  }
</style>
