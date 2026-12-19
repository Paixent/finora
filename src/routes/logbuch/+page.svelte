<script lang="ts">
  import { onMount } from 'svelte';
  import { api, chooseSavePath } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { categoryName, describe } from '$lib/describe';
  import { formatDateTime, t } from '$lib/i18n/index.svelte';
  import type { Level, LogEntry, LogFilter } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';

  const PAGE = 100;

  let category = $state('');
  let level = $state<Level | ''>('');
  let search = $state('');
  let from = $state('');
  let to = $state('');

  let entries = $state<LogEntry[]>([]);
  let total = $state(0);
  let categories = $state<string[]>([]);
  let open = $state<Set<number>>(new Set());
  let message = $state<{ kind: 'ok' | 'error'; text: string } | null>(null);
  let loading = $state(false);

  const filter = $derived<LogFilter>({
    category: category || null,
    level: level || null,
    search: search.trim() || null,
    from: from || null,
    to: to || null
  });
  const filtered = $derived(!!(category || level || search || from || to));

  async function load(append = false) {
    loading = true;
    try {
      const page = await api.logbookQuery({ ...filter, limit: PAGE, offset: append ? entries.length : 0 });
      entries = append ? [...entries, ...page.entries] : page.entries;
      total = page.total;
    } catch (e) {
      message = { kind: 'error', text: errorText(e) };
    } finally {
      loading = false;
    }
  }

  // Neu laden, sobald sich ein Filter ändert (Suche leicht verzögert).
  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    void filter;
    clearTimeout(timer);
    timer = setTimeout(() => load(), 200);
    return () => clearTimeout(timer);
  });

  onMount(async () => {
    categories = await api.logbookCategories().catch(() => []);
  });

  function toggle(id: number) {
    const next = new Set(open);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    open = next;
  }

  function resetFilters() {
    category = '';
    level = '';
    search = '';
    from = '';
    to = '';
  }

  async function exportAs(format: 'csv' | 'json') {
    message = null;
    const date = new Date().toISOString().slice(0, 10);
    const path = await chooseSavePath(`${t('logbook.export.fileName')}-${date}.${format}`, format.toUpperCase(), [format]);
    if (!path) return;
    try {
      const count = await api.logbookExport(path, format, filter);
      message = { kind: 'ok', text: t('logbook.export.done', { count }) };
      load();
    } catch (e) {
      message = { kind: 'error', text: errorText(e) };
    }
  }

  function detailRows(entry: LogEntry): [string, string][] {
    return Object.entries(entry.details ?? {}).map(([k, v]) => [k, typeof v === 'object' ? JSON.stringify(v) : String(v)]);
  }
</script>

<header class="head">
  <div>
    <h1>{t('logbook.title')}</h1>
    <p class="muted intro">{t('logbook.intro')}</p>
  </div>
  <div class="export">
    <button class="btn" onclick={() => exportAs('csv')}><Icon name="download" size={16} />{t('logbook.export.csv')}</button>
    <button class="btn" onclick={() => exportAs('json')}><Icon name="download" size={16} />{t('logbook.export.json')}</button>
  </div>
</header>

<div class="filters" role="search">
  <label>
    <span>{t('logbook.filter.category')}</span>
    <select bind:value={category}>
      <option value="">{t('logbook.filter.allCategories')}</option>
      {#each categories as c}<option value={c}>{categoryName(c)}</option>{/each}
    </select>
  </label>
  <label>
    <span>{t('logbook.filter.level')}</span>
    <select bind:value={level}>
      <option value="">{t('logbook.filter.allLevels')}</option>
      <option value="info">{t('logbook.level.info')}</option>
      <option value="warn">{t('logbook.level.warn')}</option>
      <option value="error">{t('logbook.level.error')}</option>
    </select>
  </label>
  <label class="grow">
    <span>{t('logbook.filter.search')}</span>
    <input type="search" bind:value={search} />
  </label>
  <label>
    <span>{t('logbook.filter.from')}</span>
    <input type="date" bind:value={from} />
  </label>
  <label>
    <span>{t('logbook.filter.to')}</span>
    <input type="date" bind:value={to} />
  </label>
  {#if filtered}
    <button class="btn ghost reset" onclick={resetFilters}>{t('logbook.filter.reset')}</button>
  {/if}
</div>

{#if message}
  <p class="notice" class:error={message.kind === 'error'} role="status">{message.text}</p>
{/if}

{#if entries.length === 0 && !loading}
  <p class="empty muted">{t('logbook.empty')}</p>
{:else}
  <table>
    <thead>
      <tr>
        <th class="time">{t('logbook.col.time')}</th>
        <th class="cat">{t('logbook.col.category')}</th>
        <th>{t('logbook.col.event')}</th>
        <th class="more"><span class="visually-hidden">{t('logbook.details.show')}</span></th>
      </tr>
    </thead>
    <tbody>
      {#each entries as entry (entry.id)}
        {@const id = entry.id ?? 0}
        <tr class={entry.level}>
          <td class="time">{formatDateTime(entry.ts)}</td>
          <td class="cat">
            <span class="dot" title={t(`logbook.level.${entry.level}`)}></span>{categoryName(entry.category)}
          </td>
          <td class="event">
            {describe(entry)}
            {#if entry.level !== 'info'}<span class="level">{t(`logbook.level.${entry.level}`)}</span>{/if}
          </td>
          <td class="more">
            {#if Object.keys(entry.details ?? {}).length}
              <button
                class="toggle"
                aria-expanded={open.has(id)}
                aria-label={open.has(id) ? t('logbook.details.hide') : t('logbook.details.show')}
                onclick={() => toggle(id)}
              >
                <svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg>
              </button>
            {/if}
          </td>
        </tr>
        {#if open.has(id)}
          <tr class="details">
            <td></td>
            <td colspan="3">
              <dl>
                <dt>action</dt><dd>{entry.action}</dd>
                {#each detailRows(entry) as [k, v]}<dt>{k}</dt><dd>{v}</dd>{/each}
              </dl>
            </td>
          </tr>
        {/if}
      {/each}
    </tbody>
  </table>
  <div class="foot">
    <span class="muted">{t('logbook.count', { shown: entries.length, total })}</span>
    {#if entries.length < total}
      <button class="btn" disabled={loading} onclick={() => load(true)}>{t('logbook.more')}</button>
    {/if}
  </div>
{/if}

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 24px;
  }

  .intro {
    margin-top: 6px;
    max-width: 56ch;
  }

  .export {
    display: flex;
    gap: 8px;
    flex: none;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
    padding: 14px;
    margin-bottom: 16px;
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
    min-width: 160px;
  }

  .filters input,
  .filters select {
    height: 34px;
    font-size: var(--text-s);
  }

  .reset {
    height: 34px;
  }

  .notice {
    margin-bottom: 14px;
  }

  .empty {
    padding: 40px 0;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
  }

  th {
    text-align: left;
    font-weight: 560;
    color: var(--ink-3);
    padding: 6px 10px;
    border-bottom: 1px solid var(--line-strong);
  }

  td {
    padding: 10px;
    border-bottom: 1px solid var(--line);
    vertical-align: top;
  }

  .time {
    width: 190px;
    white-space: nowrap;
    color: var(--ink-2);
  }

  .cat {
    width: 150px;
    white-space: nowrap;
  }

  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 8px;
    border-radius: 50%;
    background: var(--ink-3);
    vertical-align: 1px;
  }

  tr.warn .dot {
    background: var(--warn);
  }

  tr.error .dot {
    background: var(--danger);
  }

  .level {
    margin-left: 8px;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: var(--text-xs);
    background: var(--warn-soft);
    color: var(--warn);
  }

  tr.error .level {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .more {
    width: 36px;
    text-align: right;
  }

  .toggle {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .toggle:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .toggle[aria-expanded='true'] svg {
    transform: rotate(180deg);
  }

  tr.details td {
    padding-top: 0;
    background: transparent;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 16px;
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: var(--text-xs);
  }

  dt {
    color: var(--ink-3);
  }

  dd {
    margin: 0;
    word-break: break-all;
  }

  .foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 16px;
    font-size: var(--text-s);
  }
</style>
