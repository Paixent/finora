<!--
  Buchungen per KI zuordnen: 1. Vorschau (genau das, was gesendet wird),
  2. Warten, 3. Vorschläge prüfen und anpassen, 4. Ergebnis.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { api, asApiError, onAiProgress } from '$lib/api';
  import { ai, categoryLabels, providerShort } from '$lib/ai.svelte';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { formatMoney, refreshCategories } from '$lib/ledger.svelte';
  import type { AiApplyResult, AiItem, AiPreview, AiRunResult, RuleInput } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import CategorySelect from '../ledger/CategorySelect.svelte';

  let {
    open = $bindable(false),
    ids = [],
    onapplied
  }: { open?: boolean; ids?: string[]; onapplied?: () => void } = $props();

  type Step = 'loading' | 'preview' | 'running' | 'review' | 'done' | 'error';
  type Row = { category: string; use: boolean; rule: boolean };

  let step = $state<Step>('loading');
  let error = $state<string | null>(null);
  let preview = $state<AiPreview | null>(null);
  let result = $state<AiRunResult | null>(null);
  let rows = $state<Record<number, Row>>({});
  let applied = $state<AiApplyResult | null>(null);
  let progress = $state({ done: 0, total: 0 });
  let showRaw = $state(false);
  let busy = $state(false);

  let unlisten: (() => void) | null = null;
  onDestroy(() => unlisten?.());

  // Nur beim Öffnen neu beginnen, nicht wenn sich z. B. die Kategorien ändern.
  $effect(() => {
    if (open) untrack(start);
  });

  async function start() {
    step = 'loading';
    error = null;
    preview = null;
    result = null;
    applied = null;
    showRaw = false;
    try {
      preview = await api.aiPrepare(categoryLabels(), ids);
      step = 'preview';
    } catch (e) {
      error = errorText(e);
      step = 'error';
    }
  }

  async function send() {
    if (!preview) return;
    step = 'running';
    progress = { done: 0, total: preview.payloads.length };
    unlisten?.();
    unlisten = await onAiProgress((p) => (progress = p));
    try {
      result = await api.aiRun(preview.id);
      const next: Record<number, Row> = {};
      for (const s of result.suggestions) {
        next[s.item] = {
          category: s.categoryId ?? '',
          use: !!s.categoryId && s.confidence !== 'low',
          rule: !!s.rule && s.confidence === 'high'
        };
      }
      rows = next;
      step = 'review';
    } catch (e) {
      error = errorText(asApiError(e));
      step = 'error';
    } finally {
      unlisten?.();
      unlisten = null;
    }
  }

  const itemsById = $derived(new Map((preview?.items ?? []).map((i) => [i.item, i])));
  const assigned = $derived(result?.suggestions.filter((s) => s.categoryId).length ?? 0);
  const chosen = $derived(result?.suggestions.filter((s) => rows[s.item]?.use && rows[s.item]?.category) ?? []);
  const chosenTx = $derived(chosen.reduce((n, s) => n + s.ids.length, 0));
  const chosenRules = $derived(chosen.filter((s) => s.rule && rows[s.item]?.rule).length);

  async function apply() {
    if (!result) return;
    busy = true;
    try {
      const items = chosen.map((s) => ({ ids: s.ids, categoryId: rows[s.item].category }));
      const rules: RuleInput[] = chosen
        .filter((s) => s.rule && rows[s.item].rule)
        .map((s) => ({
          categoryId: rows[s.item].category,
          field: s.rule!.field,
          operator: s.rule!.operator,
          pattern: s.rule!.pattern,
          direction: s.rule!.direction,
          priority: 0,
          enabled: true
        }));
      applied = await api.aiApply(items, rules);
      step = 'done';
      await refreshCategories();
      onapplied?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function setAll(use: boolean) {
    for (const s of result?.suggestions ?? []) {
      const r = rows[s.item];
      if (r) r.use = use && !!r.category;
    }
  }

  /** Text mit hervorgehobenen Platzhaltern wie [IBAN]. */
  function parts(text: string | null): { text: string; mark: boolean }[] {
    if (!text) return [];
    return text
      .split(/(\[[^\]]+\])/)
      .filter(Boolean)
      .map((p) => ({ text: p, mark: /^\[[^\]]+\]$/.test(p) }));
  }

  function amountOf(i: AiItem): string {
    if (i.amount === null) return t(i.direction === 'in' ? 'ai.dir.in' : 'ai.dir.out');
    return formatMoney(i.amount, 'EUR', true);
  }

  function ruleText(s: AiRunResult['suggestions'][number]): string {
    if (!s.rule) return '';
    return t(`ai.review.rule.${s.rule.field}`, { pattern: s.rule.pattern });
  }

  const providerLabel = $derived(preview ? providerShort(preview.provider) : '');
  const local = $derived(preview?.provider === 'ollama');
</script>

{#snippet text(value: string | null)}
  {#each parts(value) as p}{#if p.mark}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}
{/snippet}

<Dialog bind:open title={t('ai.dialog.title')} wide>
  {#if step === 'loading'}
    <p class="muted">{t('ai.dialog.preparing')}</p>
  {:else if step === 'error'}
    <p class="notice error" role="alert">{error}</p>
  {:else if step === 'preview' && preview}
    <p class="lead">
      {t('ai.preview.lead', {
        count: preview.transactions,
        items: preview.items.length,
        provider: providerLabel,
        model: preview.model || t('settings.ai.model.default')
      })}
    </p>
    <ul class="facts">
      <li class:local><Icon name="shield" size={16} />{local ? t('ai.preview.local') : t('ai.preview.anonymized')}</li>
      {#if preview.examples}<li><Icon name="check" size={16} />{t('ai.preview.examples', { count: preview.examples })}</li>{/if}
      {#if !ai.view?.settings.sendAmounts}<li><Icon name="check" size={16} />{t('ai.preview.noAmounts')}</li>{/if}
      {#if preview.payloads.length > 1}<li><Icon name="info" size={16} />{t('ai.preview.requests', { count: preview.payloads.length })}</li>{/if}
    </ul>
    {#if preview.remaining}<p class="notice">{t('ai.preview.remaining', { count: preview.remaining })}</p>{/if}

    <div class="table" role="table" aria-label={t('ai.preview.tableLabel')}>
      <div class="tr th" role="row">
        <span role="columnheader">{t('ai.col.counterparty')}</span>
        <span role="columnheader">{t('ai.col.purpose')}</span>
        <span role="columnheader" class="num">{t('ai.col.amount')}</span>
      </div>
      {#each preview.items as i (i.item)}
        <div class="tr" role="row">
          <span role="cell" class="cp">{@render text(i.counterparty)}{#if i.count > 1}<em class="count">{t('ai.col.times', { count: i.count })}</em>{/if}</span>
          <span role="cell" class="purpose">{@render text(i.purpose ?? i.bookingText)}</span>
          <span role="cell" class="num">{amountOf(i)}</span>
        </div>
      {/each}
    </div>

    <button class="link-btn" type="button" aria-expanded={showRaw} onclick={() => (showRaw = !showRaw)}>
      {showRaw ? t('ai.preview.hideRaw') : t('ai.preview.showRaw')}
    </button>
    {#if showRaw}
      <p class="muted small-text">{t('ai.preview.rawHint')}</p>
      <pre class="raw">{preview.systemPrompt}

{preview.payloads.join('\n\n')}</pre>
    {/if}
  {:else if step === 'running'}
    <div class="waiting" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <p>
        {t('ai.running', { provider: providerLabel })}
        {#if progress.total > 1}<br /><span class="muted">{t('ai.running.part', { done: Math.min(progress.done + 1, progress.total), total: progress.total })}</span>{/if}
      </p>
    </div>
  {:else if step === 'review' && result}
    <p class="lead">{t('ai.review.lead', { assigned, count: result.suggestions.length })}</p>
    {#if result.failed}
      <p class="notice warn">{t('ai.review.failed', { count: result.failed, total: result.requests })}{#if result.error}{': '}{errorText(result.error)}{/if}</p>
    {/if}
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
    <div class="bulk">
      <button class="link-btn" type="button" onclick={() => setAll(true)}>{t('ai.review.all')}</button>
      <button class="link-btn" type="button" onclick={() => setAll(false)}>{t('ai.review.none')}</button>
    </div>
    <ul class="suggestions">
      {#each result.suggestions as s (s.item)}
        {@const i = itemsById.get(s.item)}
        {@const r = rows[s.item]}
        {#if i && r}
          <li class:off={!r.use}>
            <input
              type="checkbox"
              aria-label={t('ai.review.use')}
              bind:checked={r.use}
              disabled={!r.category}
            />
            <div class="what">
              <strong>{@render text(i.counterparty ?? i.bookingText)}</strong>
              <span class="muted">{@render text(i.purpose)}</span>
              <span class="meta">
                {amountOf(i)}{#if s.ids.length > 1}{' · '}{t('ai.col.times', { count: s.ids.length })}{/if}
                · <span class={`conf ${s.confidence}`}>{t(`ai.conf.${s.confidence}`)}</span>
              </span>
              {#if s.rule && r.category}
                <label class="rule">
                  <input type="checkbox" bind:checked={r.rule} disabled={!r.use} />
                  {ruleText(s)}
                </label>
              {/if}
            </div>
            <div class="cat">
              <CategorySelect
                bind:value={r.category}
                compact
                noneLabel={t('ai.review.noSuggestion')}
                onchange={(v) => (r.use = !!v)}
              />
            </div>
          </li>
        {/if}
      {/each}
    </ul>
  {:else if step === 'done' && applied}
    <div class="done">
      <Icon name="check" size={28} />
      <p class="lead">{t('ai.done.transactions', { count: applied.transactions })}</p>
      {#if applied.rules}<p>{t('ai.done.rules', { count: applied.rules })}{#if applied.byRules}{' '}{t('ai.done.byRules', { count: applied.byRules })}{/if}</p>{/if}
      <p class="muted">{t('ai.done.hint')}</p>
    </div>
  {/if}

  {#snippet footer()}
    {#if step === 'preview'}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="button" onclick={send}>
        <Icon name="wand" size={16} />{t('ai.preview.send', { provider: providerLabel })}
      </button>
    {:else if step === 'review'}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="button" disabled={busy || !chosen.length} onclick={apply}>
        {t('ai.review.apply', { count: chosenTx })}{#if chosenRules}{' · '}{t('ai.review.applyRules', { count: chosenRules })}{/if}
      </button>
    {:else if step === 'running'}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    {:else}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.close')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .lead {
    font-size: var(--text-m);
    margin-bottom: 10px;
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin: 0 0 14px;
    padding: 0;
    list-style: none;
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .facts li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .facts li.local {
    color: var(--ok);
    font-weight: 560;
  }

  .notice {
    margin-bottom: 12px;
  }

  .table {
    max-height: 320px;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    font-size: var(--text-s);
  }

  .tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) 110px;
    gap: 12px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--line);
  }

  .tr:last-child {
    border-bottom: 0;
  }

  .th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
    color: var(--ink-2);
    font-weight: 600;
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .cp,
  .purpose {
    overflow-wrap: anywhere;
  }

  .count {
    margin-left: 6px;
    font-style: normal;
    color: var(--ink-3);
  }

  mark {
    padding: 0 3px;
    border-radius: 3px;
    background: var(--accent-soft);
    color: var(--accent-strong);
    font-weight: 600;
  }

  .link-btn {
    margin-top: 10px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .small-text {
    margin-top: 6px;
    font-size: var(--text-xs);
  }

  .raw {
    max-height: 260px;
    overflow: auto;
    margin-top: 6px;
    padding: 10px 12px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: 12px;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .waiting {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 28px 4px;
  }

  .spinner {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 3px solid var(--line);
    border-top-color: var(--accent);
    animation: spin 900ms linear infinite;
    flex-shrink: 0;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .bulk {
    display: flex;
    gap: 14px;
    margin: -4px 0 4px;
  }

  .suggestions {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 420px;
    overflow: auto;
  }

  .suggestions li {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) 250px;
    gap: 12px;
    align-items: start;
    padding: 10px 2px;
    border-bottom: 1px solid var(--line);
  }

  .suggestions li.off .what {
    opacity: 0.6;
  }

  .suggestions input[type='checkbox'] {
    margin-top: 3px;
  }

  .what {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: var(--text-s);
    overflow-wrap: anywhere;
  }

  .meta {
    color: var(--ink-3);
    font-size: var(--text-xs);
  }

  .conf.high {
    color: var(--ok);
  }

  .conf.low {
    color: var(--warn);
  }

  .rule {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    color: var(--ink-2);
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .cat :global(select) {
    width: 100%;
  }

  .done {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 18px 0;
    text-align: center;
    color: var(--ok);
  }

  .done p {
    color: var(--ink);
  }

  .done .muted {
    color: var(--ink-2);
    font-size: var(--text-s);
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }
</style>
