<!-- Ein- oder Auszahlung für einen Spartopf eintragen, ändern oder löschen. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { formatMoney, isoDate, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { Goal, GoalEntry } from '$lib/types';
  import Dialog from '../Dialog.svelte';

  let {
    open = $bindable(false),
    goal,
    entry = null,
    direction: preset = 'in',
    onsaved
  }: {
    open?: boolean;
    goal: Goal | null;
    entry?: GoalEntry | null;
    direction?: 'in' | 'out';
    onsaved?: (g: Goal) => void;
  } = $props();

  let direction = $state<'in' | 'out'>('in');
  let amountText = $state('');
  let date = $state('');
  let note = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (open) untrack(fill);
  });

  function fill() {
    error = null;
    direction = entry ? (entry.amount < 0 ? 'out' : 'in') : preset;
    amountText = entry ? moneyInput(Math.abs(entry.amount)) : '';
    date = entry?.date ?? isoDate(new Date());
    note = entry?.note ?? '';
  }

  // Was höchstens abgehoben werden kann
  const available = $derived(goal ? goal.saved - (entry ? entry.amount : 0) : 0);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!goal) return;
    const cents = parseMoney(amountText);
    if (!cents) {
      error = t('errors.invalid.amount');
      return;
    }
    busy = true;
    error = null;
    try {
      const g = await api.saveGoalEntry({
        id: entry?.id ?? null,
        goalId: goal.id,
        date,
        amount: direction === 'out' ? -Math.abs(cents) : Math.abs(cents),
        note
      });
      onsaved?.(g);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!entry) return;
    busy = true;
    try {
      const g = await api.deleteGoalEntry(entry.id);
      onsaved?.(g);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={entry ? t('goals.entry.edit') : direction === 'out' ? t('goals.withdraw') : t('goals.deposit')}>
  <form id="entry-form" onsubmit={save}>
    {#if goal}<p class="muted for">{t('goals.entry.for', { name: goal.name, amount: formatMoney(goal.saved) })}</p>{/if}
    <div class="segmented" role="radiogroup" aria-label={t('goals.entry.direction')}>
      <button type="button" role="radio" aria-checked={direction === 'in'} class:active={direction === 'in'} onclick={() => (direction = 'in')}>{t('goals.entry.in')}</button>
      <button type="button" role="radio" aria-checked={direction === 'out'} class:active={direction === 'out'} onclick={() => (direction = 'out')}>{t('goals.entry.out')}</button>
    </div>
    <div class="grid">
      <div class="field">
        <label for="entry-amount">{t('goals.entry.amount')}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="entry-amount" type="text" inputmode="decimal" placeholder="0,00" bind:value={amountText} required autofocus />
        {#if direction === 'out' && available > 0}
          <button type="button" class="link-btn hint" onclick={() => (amountText = moneyInput(available))}>
            {t('goals.entry.all', { amount: formatMoney(available) })}
          </button>
        {/if}
      </div>
      <label class="field">
        <span>{t('goals.entry.date')}</span>
        <input type="date" bind:value={date} required />
      </label>
    </div>
    <label class="field">
      <span>{t('goals.entry.note')}</span>
      <input type="text" bind:value={note} maxlength="200" placeholder={direction === 'out' ? t('goals.entry.placeholder.out') : t('goals.entry.placeholder.in')} />
    </label>
    <p class="muted small">{t('goals.entry.info')}</p>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if entry}
      <button class="btn ghost left" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
    {/if}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form="entry-form" disabled={busy}>{t('common.save')}</button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
    width: min(440px, 80vw);
  }

  .for {
    margin-top: -4px;
    font-size: var(--text-s);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    align-items: start;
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

  .segmented {
    display: flex;
    justify-self: start;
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

  .hint {
    justify-self: start;
    font-weight: 400;
  }

  .small {
    font-size: var(--text-xs);
  }

  .left {
    margin-right: auto;
    color: var(--danger);
  }

  @media (max-width: 640px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }
</style>
