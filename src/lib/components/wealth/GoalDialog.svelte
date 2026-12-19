<!-- Sparziel, Rücklage oder Notgroschen anlegen und bearbeiten. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { formatMoney, isoDate, ledger, moneyInput, parseMoney } from '$lib/ledger.svelte';
  import type { Goal, GoalKind } from '$lib/types';
  import { goalKindName, goalKinds } from '$lib/wealth';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    goal = null,
    preset = null,
    suggested = 0,
    onsaved
  }: {
    open?: boolean;
    goal?: Goal | null;
    /** Vorgaben für einen neuen Topf, z. B. Notgroschen */
    preset?: { kind: GoalKind; name: string; target: number | null } | null;
    /** Empfohlener Notgroschen */
    suggested?: number;
    onsaved?: (g: Goal | null) => void;
  } = $props();

  let name = $state('');
  let kind = $state<GoalKind>('goal');
  let targetText = $state('');
  let targetDate = $state('');
  let monthlyText = $state('');
  let accountId = $state('');
  let initialText = $state('');
  let note = $state('');
  let done = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  $effect(() => {
    if (open) untrack(fill);
  });

  function fill() {
    error = null;
    confirmDelete = false;
    name = goal?.name ?? preset?.name ?? '';
    kind = goal?.kind ?? preset?.kind ?? 'goal';
    const target = goal?.targetAmount ?? preset?.target ?? null;
    targetText = target ? moneyInput(target) : '';
    targetDate = goal?.targetDate ?? '';
    monthlyText = goal?.monthly ? moneyInput(goal.monthly) : '';
    accountId = goal?.accountId ?? ledger.accounts.find((a) => a.kind === 'savings' && !a.archived)?.id ?? '';
    initialText = '';
    note = goal?.note ?? '';
    done = !!goal?.doneAt;
  }

  const accounts = $derived(ledger.accounts.filter((a) => !a.archived || a.id === goal?.accountId));

  // Was im Monat nötig ist, um das Datum zu schaffen (wie im Rust-Kern)
  const needed = $derived.by(() => {
    const target = parseMoney(targetText);
    if (!target || !/^\d{4}-\d{2}-\d{2}$/.test(targetDate)) return null;
    const saved = (goal?.saved ?? 0) + (goal ? 0 : (parseMoney(initialText) ?? 0));
    const remaining = Math.abs(target) - saved;
    if (remaining <= 0) return null;
    const now = new Date();
    const paid = goal ? goal.thisMonth > 0 : (parseMoney(initialText) ?? 0) > 0;
    const left = (Number(targetDate.slice(0, 4)) - now.getFullYear()) * 12 + Number(targetDate.slice(5, 7)) - 1 - now.getMonth();
    const months = Math.max(0, left) + (paid ? 0 : 1);
    return { amount: Math.ceil(remaining / Math.max(1, months)), months };
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const target = targetText.trim() ? parseMoney(targetText) : null;
    const monthly = monthlyText.trim() ? parseMoney(monthlyText) : null;
    const initial = initialText.trim() ? parseMoney(initialText) : null;
    if ((targetText.trim() && target === null) || (monthlyText.trim() && monthly === null) || (initialText.trim() && initial === null)) {
      error = t('errors.invalid.amount');
      return;
    }
    busy = true;
    error = null;
    try {
      const g = await api.saveGoal({
        id: goal?.id ?? null,
        name,
        kind,
        targetAmount: target === null ? null : Math.abs(target),
        targetDate: targetDate || null,
        monthly: monthly === null ? null : Math.abs(monthly),
        accountId: accountId || null,
        note,
        done,
        initial: initial === null ? null : Math.abs(initial)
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
    if (!goal) return;
    busy = true;
    try {
      await api.deleteGoal(goal.id);
      onsaved?.(null);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  const today = isoDate(new Date());
</script>

<Dialog bind:open title={goal ? t('goals.edit') : t('goals.add')}>
  <form id="goal-form" onsubmit={save}>
    <div class="segmented" role="radiogroup" aria-label={t('goals.field.kind')}>
      {#each goalKinds as k}
        <button type="button" role="radio" aria-checked={kind === k} class:active={kind === k} onclick={() => (kind = k)}>{goalKindName(k)}</button>
      {/each}
    </div>
    <p class="kind-hint muted">{t(`goals.kind.${kind}.hint`)}</p>

    <label class="field">
      <span>{t('goals.field.name')}</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" bind:value={name} required maxlength="80" placeholder={t(`goals.placeholder.${kind}`)} autofocus={!goal} />
    </label>

    <div class="grid">
      <div class="field">
        <span class="with-info">
          <label for="goal-target">{kind === 'goal' ? t('goals.field.target') : t('goals.field.targetOptional')}</label>
          <InfoTip topic={t('goals.field.target')} text={t('goals.field.target.info')} />
        </span>
        <input id="goal-target" type="text" inputmode="decimal" placeholder="0,00" bind:value={targetText} required={kind === 'goal'} />
        {#if kind === 'emergency' && suggested > 0}
          <button type="button" class="link-btn hint" onclick={() => (targetText = moneyInput(suggested))}>
            {t('goals.emergency.adopt', { amount: formatMoney(suggested) })}
          </button>
        {/if}
      </div>
      <label class="field">
        <span>{t('goals.field.date')}</span>
        <input type="date" bind:value={targetDate} min={goal ? undefined : today} />
      </label>
    </div>

    <div class="grid">
      <div class="field">
        <span class="with-info">
          <label for="goal-monthly">{t('goals.field.monthly')}</label>
          <InfoTip topic={t('goals.field.monthly')} text={t('goals.field.monthly.info')} />
        </span>
        <input id="goal-monthly" type="text" inputmode="decimal" placeholder={needed ? moneyInput(needed.amount) : '0,00'} bind:value={monthlyText} />
        {#if needed}
          <button type="button" class="link-btn hint" onclick={() => (monthlyText = moneyInput(needed.amount))}>
            {t('goals.neededHint', { amount: formatMoney(needed.amount) })}
          </button>
        {/if}
      </div>
      {#if !goal}
        <label class="field">
          <span>{t('goals.field.initial')}</span>
          <input type="text" inputmode="decimal" placeholder="0,00" bind:value={initialText} />
        </label>
      {/if}
    </div>

    <div class="field">
      <span class="with-info">
        <label for="goal-account">{t('goals.field.account')}</label>
        <InfoTip topic={t('goals.field.account')} text={t('goals.field.account.info')} />
      </span>
      <select id="goal-account" bind:value={accountId}>
        <option value="">{t('goals.noAccount')}</option>
        {#each accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
      </select>
    </div>

    <label class="field">
      <span>{t('contracts.field.note')}</span>
      <textarea rows="2" bind:value={note} maxlength="500"></textarea>
    </label>

    {#if goal}
      <label class="check">
        <input type="checkbox" bind:checked={done} />
        <span>{t('goals.field.done')}</span>
        <InfoTip topic={t('goals.field.done')} text={t('goals.field.done.info')} />
      </label>
    {/if}

    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if goal}
      {#if confirmDelete}
        <span class="confirm">{t('goals.delete.confirm')}</span>
        <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
        <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
      {:else}
        <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
      {/if}
    {/if}
    {#if !confirmDelete}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="submit" form="goal-form" disabled={busy}>{t('common.save')}</button>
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
    align-items: start;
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

  /* Gleich hohe Beschriftungen, auch mit Info-Knopf */
  .field > span:first-child {
    display: flex;
    align-items: center;
    height: 20px;
  }

  .with-info {
    gap: 2px;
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

  .kind-hint {
    margin-top: -6px;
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

  .hint {
    justify-self: start;
    font-weight: 400;
    text-align: left;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-s);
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
    .grid {
      grid-template-columns: 1fr;
    }
  }
</style>
