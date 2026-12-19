<!-- Regel anlegen oder bearbeiten, mit Live-Vorschau der Treffer. -->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { formatDay, moneyInput, parseMoney, refreshCategories } from '$lib/ledger.svelte';
  import type { Direction, Rule, RuleField, RuleInput, RuleOp, RuleTest } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';
  import CategorySelect from './CategorySelect.svelte';
  import Money from './Money.svelte';

  let {
    open = $bindable(false),
    rule = null,
    onsaved
  }: {
    open?: boolean;
    rule?: Rule | null;
    onsaved?: (changed: number) => void;
  } = $props();

  let field = $state<RuleField>('counterparty');
  let operator = $state<RuleOp>('contains');
  let pattern = $state('');
  let direction = $state<Direction | ''>('');
  let minText = $state('');
  let maxText = $state('');
  let categoryId = $state('');
  let priority = $state(0);
  let enabled = $state(true);
  let test = $state<RuleTest | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (!open) return;
    error = null;
    test = null;
    field = rule?.field ?? 'counterparty';
    operator = rule?.operator ?? 'contains';
    pattern = rule?.pattern ?? '';
    direction = rule?.direction ?? '';
    minText = rule?.amountMin != null ? moneyInput(rule.amountMin) : '';
    maxText = rule?.amountMax != null ? moneyInput(rule.amountMax) : '';
    categoryId = rule?.categoryId ?? '';
    priority = rule?.priority ?? 0;
    enabled = rule?.enabled ?? true;
  });

  function input(): RuleInput | null {
    const min = minText.trim() ? parseMoney(minText) : null;
    const max = maxText.trim() ? parseMoney(maxText) : null;
    if ((minText.trim() && min === null) || (maxText.trim() && max === null)) return null;
    return {
      id: rule?.id ?? null,
      categoryId,
      field,
      operator,
      pattern,
      direction: direction || null,
      amountMin: min === null ? null : Math.abs(min),
      amountMax: max === null ? null : Math.abs(max),
      priority: Number(priority) || 0,
      enabled
    };
  }

  // Treffer live zählen, leicht verzögert.
  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    const i = open ? input() : null;
    clearTimeout(timer);
    if (!i || !i.pattern.trim() || !i.categoryId) {
      test = null;
      return;
    }
    timer = setTimeout(async () => {
      test = await api.testRule(i).catch(() => null);
    }, 300);
    return () => clearTimeout(timer);
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const i = input();
    if (!i) {
      error = t('errors.invalid.amount');
      return;
    }
    if (!i.categoryId) {
      error = t('errors.invalid.category');
      return;
    }
    busy = true;
    error = null;
    try {
      await api.saveRule(i);
      const changed = await api.applyRules();
      await refreshCategories();
      onsaved?.(changed);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!rule) return;
    busy = true;
    try {
      await api.deleteRule(rule.id);
      await refreshCategories();
      onsaved?.(0);
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={rule ? t('rules.edit') : t('rules.add')} wide>
  <form id="rule-form" onsubmit={save}>
    <p class="sentence">{t('rules.sentence.if')}</p>
    <div class="grid three">
      <label class="field">
        <span>{t('rules.field.field')}</span>
        <select bind:value={field}>
          {#each ['counterparty', 'purpose', 'any', 'iban'] as f}<option value={f}>{t(`rules.field.${f}`)}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>{t('rules.field.operator')}</span>
        <select bind:value={operator}>
          {#each ['contains', 'starts_with', 'equals'] as o}<option value={o}>{t(`rules.op.${o}`)}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>{t('rules.field.pattern')}</span>
        <input type="text" bind:value={pattern} required placeholder={field === 'iban' ? 'DE00 …' : t('rules.placeholder.pattern')} />
      </label>
    </div>

    <div class="grid three">
      <label class="field">
        <span>{t('rules.field.direction')}</span>
        <select bind:value={direction}>
          <option value="">{t('rules.direction.any')}</option>
          <option value="out">{t('rules.direction.out')}</option>
          <option value="in">{t('rules.direction.in')}</option>
        </select>
      </label>
      <label class="field">
        <span>{t('rules.field.min')}</span>
        <input type="text" inputmode="decimal" bind:value={minText} placeholder={t('rules.placeholder.optional')} />
      </label>
      <label class="field">
        <span>{t('rules.field.max')}</span>
        <input type="text" inputmode="decimal" bind:value={maxText} placeholder={t('rules.placeholder.optional')} />
      </label>
    </div>

    <p class="sentence">{t('rules.sentence.then')}</p>
    <div class="grid two">
      <label class="field">
        <span>{t('rules.field.category')}</span>
        <CategorySelect bind:value={categoryId} noneLabel={t('rules.chooseCategory')} />
      </label>
      <div class="field">
        <span class="with-info">
          <label for="rule-prio">{t('rules.field.priority')}</label>
          <InfoTip topic={t('rules.field.priority')} text={t('rules.field.priority.info')} />
        </span>
        <input id="rule-prio" type="number" bind:value={priority} step="1" />
      </div>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={enabled} />
      <span>{t('rules.field.enabled')}</span>
    </label>

    <div class="test" aria-live="polite">
      {#if test}
        <p><strong>{t('rules.test.count', { count: test.count })}</strong></p>
        {#if test.samples.length}
          <ul>
            {#each test.samples as s}
              <li>
                <span class="muted">{formatDay(s.bookingDate, 'short')}</span>
                <span class="who">{s.counterparty ?? s.purpose ?? '–'}</span>
                <Money cents={s.amount} />
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <p class="muted">{t('rules.test.hint')}</p>
      {/if}
    </div>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if rule}
      <button class="btn ghost left" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
    {/if}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form="rule-form" disabled={busy}>{t('rules.saveApply')}</button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 12px;
  }

  .sentence {
    font-weight: 650;
    font-size: var(--text-s);
    color: var(--ink-2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .grid {
    display: grid;
    gap: 12px;
  }

  .three {
    grid-template-columns: 1fr 1fr 1.4fr;
  }

  .two {
    grid-template-columns: 2fr 1fr;
  }

  .field {
    display: grid;
    gap: 5px;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input,
  .field :global(select) {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .test {
    padding: 12px 14px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .test ul {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
  }

  .test li {
    display: grid;
    grid-template-columns: 90px 1fr auto;
    gap: 10px;
    padding: 3px 0;
  }

  .who {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .left {
    margin-right: auto;
    color: var(--danger);
  }
</style>
