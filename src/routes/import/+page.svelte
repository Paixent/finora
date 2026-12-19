<script lang="ts">
  import { onMount } from 'svelte';
  import { api, asApiError, chooseImportFile, onFileDrop } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { formatDateTime, t } from '$lib/i18n/index.svelte';
  import { accountName, formatDay, formatIban, formatMoney, ledger, refreshAccounts, refreshCategories } from '$lib/ledger.svelte';
  import type { AccountInput, ImportPreview, ImportRecord, ImportResult, Mapping, RowStatus } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import AiDialog from '$lib/components/ai/AiDialog.svelte';
  import { aiReady } from '$lib/ai.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import AccountDialog from '$lib/components/ledger/AccountDialog.svelte';
  import CategoryPill from '$lib/components/ledger/CategoryPill.svelte';
  import Money from '$lib/components/ledger/Money.svelte';

  let step = $state<'pick' | 'preview' | 'done'>('pick');
  let path = $state('');
  let preview = $state<ImportPreview | null>(null);
  let accountId = $state('');
  let customMapping = $state<Mapping | null>(null);
  let selected = $state<Set<number>>(new Set());
  let result = $state<ImportResult | null>(null);
  let aiOpen = $state(false);
  let history = $state<ImportRecord[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let hover = $state(false);
  let showErrors = $state(false);
  let showMapping = $state(false);
  let accountDialog = $state(false);
  let accountPreset = $state<Partial<AccountInput> | null>(null);

  function importError(e: unknown): string {
    const err = asApiError(e);
    if (err.code === 'import_format' && err.detail) return t(`import.error.${err.detail}`);
    if (err.code === 'io') return t('import.error.io');
    return errorText(e);
  }

  async function loadHistory() {
    history = await api.importHistory().catch(() => []);
  }

  onMount(() => {
    loadHistory();
    const off = onFileDrop(
      (paths) => {
        if (step !== 'done' && paths[0]) run(paths[0], null);
      },
      (over) => (hover = over)
    );
    return () => {
      off.then((f) => f());
    };
  });

  async function pick() {
    const p = await chooseImportFile(t('import.fileFilter'));
    if (p) run(p, null);
  }

  /** Vorschau (neu) erstellen. */
  async function run(file: string, account: string | null, mapping: Mapping | null = customMapping) {
    busy = true;
    error = null;
    if (file !== path) {
      customMapping = null;
      mapping = null;
      showMapping = false;
    }
    try {
      const p = await api.importPreview(file, account, mapping);
      path = file;
      preview = p;
      accountId = p.accountId ?? '';
      selected = new Set(p.rows.filter((r) => r.status === 'new').map((r) => r.index));
      step = 'preview';
      if (p.format === 'generic' && p.counts.new === 0 && p.counts.errors > 0) showMapping = true;
    } catch (e) {
      error = importError(e);
    } finally {
      busy = false;
    }
  }

  function chooseAccount(id: string) {
    if (id === '__new') {
      const p = preview;
      const sparkasse = p?.format.startsWith('sparkasse');
      const tr = p?.format === 'trade_republic';
      accountPreset = {
        name: sparkasse ? t('import.newAccount.sparkasse') : tr ? 'Trade Republic' : '',
        institution: sparkasse ? 'Sparkasse' : tr ? 'Trade Republic' : '',
        iban: p?.accountIban ?? '',
        kind: 'giro'
      };
      accountDialog = true;
      return;
    }
    run(path, id || null);
  }

  function setMapping(field: keyof Mapping, value: string) {
    if (!preview) return;
    const base = customMapping ?? preview.mapping;
    let v: Mapping[keyof Mapping];
    if (field === 'dateOrder') v = value as Mapping['dateOrder'];
    else if (field === 'decimalComma') v = value === 'comma';
    else if (field === 'headerRow') v = Math.max(0, Number(value) - 1);
    else v = value === '' ? null : Number(value);
    const next = { ...base, [field]: v } as Mapping;
    // Betrag oder Soll/Haben, nicht beides.
    if (field === 'amount' && v !== null) Object.assign(next, { debit: null, credit: null });
    if ((field === 'debit' || field === 'credit') && v !== null) next.amount = null;
    customMapping = next;
    run(path, accountId || null, next);
  }

  function toggle(i: number) {
    const next = new Set(selected);
    if (next.has(i)) next.delete(i);
    else next.add(i);
    selected = next;
  }

  async function commit() {
    if (!preview || !accountId) return;
    busy = true;
    error = null;
    try {
      result = await api.importCommit(preview.id, accountId, [...selected]);
      await Promise.all([refreshAccounts(), refreshCategories(), loadHistory()]);
      step = 'done';
    } catch (e) {
      error = importError(e);
    } finally {
      busy = false;
    }
  }

  async function undo(id: string) {
    try {
      await api.importUndo(id);
      await Promise.all([refreshAccounts(), refreshCategories(), loadHistory()]);
    } catch (e) {
      error = errorText(e);
    }
  }

  function restart() {
    step = 'pick';
    preview = null;
    result = null;
    path = '';
    customMapping = null;
    error = null;
  }

  const importable = $derived(preview?.rows.filter((r) => r.status === 'new' || r.status === 'possible') ?? []);
  const selectedCount = $derived(importable.filter((r) => selected.has(r.index)).length);
  const mapping = $derived(customMapping ?? preview?.mapping ?? null);
  const columnOptions = $derived(preview?.columns.map((c, i) => ({ value: String(i), label: c || t('import.mapping.column', { n: i + 1 }) })) ?? []);
  const mappingFields: (keyof Mapping)[] = ['date', 'amount', 'debit', 'credit', 'counterparty', 'purpose', 'iban', 'bookingText'];

  const statusOrder: RowStatus[] = ['new', 'possible', 'duplicate', 'pending'];
</script>

<header class="head">
  <div>
    <h1>{t('import.title')}</h1>
    <p class="muted intro">{t('import.intro')}</p>
  </div>
  {#if step !== 'pick'}
    <button class="btn" onclick={restart}><Icon name="back" size={16} />{t('import.another')}</button>
  {/if}
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if step === 'pick'}
  <button class="drop" class:hover onclick={pick} disabled={busy} aria-busy={busy}>
    <span class="drop-icon"><Icon name="upload" size={26} /></span>
    <strong>{busy ? t('import.reading') : t('import.drop.title')}</strong>
    <span class="muted">{t('import.drop.text')}</span>
  </button>

  <div class="formats">
    <article>
      <h2><span class="badge">CSV</span> Sparkasse</h2>
      <p>{t('import.help.sparkasse')}</p>
    </article>
    <article>
      <h2><span class="badge">CSV</span> Trade Republic <span class="beta">Beta</span></h2>
      <p>{t('import.help.tr')}</p>
    </article>
    <article>
      <h2><span class="badge">CSV</span> {t('import.help.otherTitle')}</h2>
      <p>{t('import.help.other')}</p>
    </article>
    <article class="soon">
      <h2><span class="badge">PDF</span> {t('import.help.pdfTitle')}</h2>
      <p>{t('import.help.pdf')}</p>
    </article>
  </div>

  {#if history.length}
    <section class="history">
      <h2>{t('import.history.title')}</h2>
      <ul>
        {#each history as h (h.id)}
          <li class:undone={h.undoneAt}>
            <div>
              <strong>{h.fileName ?? '–'}</strong>
              <span class="muted">
                {accountName(h.accountId)} · {formatDateTime(h.createdAt)}
                {#if h.dateFrom}{' · '}{formatDay(h.dateFrom, 'short')} – {formatDay(h.dateTo, 'short')}{/if}
              </span>
            </div>
            <span class="nums">
              {#if h.undoneAt}
                {t('import.history.undone')}
              {:else}
                {t('import.history.counts', { imported: h.imported, duplicates: h.duplicates })}
              {/if}
            </span>
            {#if !h.undoneAt}
              <a class="btn ghost small" href={`/umsaetze?import=${h.id}`}>{t('import.history.show')}</a>
              <button class="btn ghost small" onclick={() => undo(h.id)}>{t('import.history.undo')}</button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{:else if step === 'preview' && preview}
  <section class="summary">
    <div class="file">
      <Icon name="file" size={20} />
      <div>
        <strong>{preview.fileName}</strong>
        <span class="muted">
          {t(`import.format.${preview.format}`)}
          {#if preview.dateFrom}{' · '}{formatDay(preview.dateFrom)} – {formatDay(preview.dateTo)}{/if}
        </span>
      </div>
    </div>
    <label class="account">
      <span>
        {t('import.account')}
        {#if preview.matchedAccountId && preview.matchedAccountId === accountId}
          <em class="ok">{t('import.account.matched')}</em>
        {/if}
      </span>
      <select value={accountId} onchange={(e) => chooseAccount(e.currentTarget.value)} disabled={busy}>
        <option value="" disabled>{t('import.account.choose')}</option>
        {#each ledger.accounts.filter((a) => !a.archived) as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
        <option value="__new">{t('import.account.new')}</option>
      </select>
    </label>
  </section>

  {#if !accountId && preview.accountIban}
    <p class="notice">{t('import.account.unknownIban', { iban: formatIban(preview.accountIban) })}</p>
  {/if}
  {#if preview.previousImport}
    <p class="notice warn">
      {t('import.previous', { date: formatDateTime(preview.previousImport.createdAt), count: preview.previousImport.imported })}
    </p>
  {/if}
  {#if preview.format === 'trade_republic'}
    <p class="notice">{t('import.trBeta')}</p>
  {/if}

  <div class="counts">
    {#each statusOrder as s}
      <span class="chip {s}"><b>{preview.counts[s]}</b> {t(`import.status.${s}`, { count: preview.counts[s] })}</span>
    {/each}
    {#if preview.counts.errors}
      <button class="chip errors" onclick={() => (showErrors = !showErrors)}><b>{preview.counts.errors}</b> {t('import.status.errors', { count: preview.counts.errors })}</button>
    {/if}
    {#if preview.counts.zero}
      <span class="chip pending"><b>{preview.counts.zero}</b> {t('import.status.zero')}</span>
    {/if}
    <InfoTip topic={t('import.duplicates')} text={t('import.duplicates.info')} />
    {#if preview.format === 'generic'}
      <button class="btn ghost small mapbtn" onclick={() => (showMapping = !showMapping)}>
        <Icon name="sliders" size={15} />{t('import.mapping.toggle')}
      </button>
    {/if}
  </div>

  {#if showErrors && preview.errors.length}
    <div class="errors-list">
      {#each preview.errors.slice(0, 20) as e}
        <p><span class="muted">{t('import.errorLine', { line: e.line })}</span> {t(`import.rowError.${e.reason}`)} · <code>{e.text}</code></p>
      {/each}
    </div>
  {/if}

  {#if showMapping && mapping}
    <section class="mapping">
      <h2>{t('import.mapping.title')}</h2>
      <p class="muted">{t('import.mapping.text')}</p>
      <div class="map-grid">
        {#each mappingFields as f}
          <label>
            <span>{t(`import.mapping.${f}`)}</span>
            <select value={mapping[f] === null ? '' : String(mapping[f])} onchange={(e) => setMapping(f, e.currentTarget.value)}>
              <option value="">{t('import.mapping.none')}</option>
              {#each columnOptions as o}<option value={o.value}>{o.label}</option>{/each}
            </select>
          </label>
        {/each}
        <label>
          <span>{t('import.mapping.dateOrder')}</span>
          <select value={mapping.dateOrder} onchange={(e) => setMapping('dateOrder', e.currentTarget.value)}>
            <option value="dmy">31.12.2026</option>
            <option value="ymd">2026-12-31</option>
            <option value="mdy">12/31/2026</option>
          </select>
        </label>
        <label>
          <span>{t('import.mapping.decimal')}</span>
          <select value={mapping.decimalComma ? 'comma' : 'point'} onchange={(e) => setMapping('decimalComma', e.currentTarget.value)}>
            <option value="comma">1.234,56</option>
            <option value="point">1,234.56</option>
          </select>
        </label>
        <label>
          <span>{t('import.mapping.headerRow')}</span>
          <input type="number" min="1" value={mapping.headerRow + 1} onchange={(e) => setMapping('headerRow', e.currentTarget.value)} />
        </label>
      </div>
      {#if preview.sample.length}
        <div class="sample">
          <table>
            <thead><tr>{#each preview.columns as c}<th>{c}</th>{/each}</tr></thead>
            <tbody>
              {#each preview.sample as row}<tr>{#each row as cell}<td>{cell}</td>{/each}</tr>{/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {/if}

  {#if preview.rows.length}
    <div class="rows" aria-busy={busy}>
      {#each preview.rows as r (r.index)}
        {@const can = r.status === 'new' || r.status === 'possible'}
        <div class="row {r.status}">
          <input
            type="checkbox"
            disabled={!can}
            checked={can && selected.has(r.index)}
            aria-label={t('import.row.select')}
            onchange={() => toggle(r.index)}
          />
          <span class="date">{formatDay(r.bookingDate, 'short')}</span>
          <span class="text">
            <span class="who">{r.counterparty ?? r.bookingText ?? '–'}</span>
            <span class="what">{r.purpose ?? ''}</span>
            {#if r.matches}
              <span class="match">
                <Icon name="alert" size={13} />
                {t(r.matches.manual ? 'import.row.matchManual' : 'import.row.match', {
                  date: formatDay(r.matches.bookingDate, 'short'),
                  who: r.matches.counterparty ?? '–',
                  amount: formatMoney(r.matches.amount)
                })}
              </span>
            {/if}
          </span>
          <span class="cat"><CategoryPill id={r.categoryId} /></span>
          <span class="amount"><Money cents={r.amount} currency={r.currency} /></span>
          <span class="status">{#if r.status !== 'new'}<span class="tag {r.status}">{t(`import.status.short.${r.status}`)}</span>{/if}</span>
        </div>
      {/each}
    </div>
  {/if}

  <div class="commit">
    <span class="muted">
      {#if !accountId}{t('import.chooseFirst')}{:else}{t('import.selected', { count: selectedCount })}{/if}
    </span>
    <button class="btn primary large" disabled={busy || !accountId || selectedCount === 0} onclick={commit}>
      {t('import.commit', { count: selectedCount })}
    </button>
  </div>
{:else if step === 'done' && result}
  <section class="done">
    <span class="tick"><Icon name="check" size={28} /></span>
    <h2>{t('import.done.title', { count: result.imported })}</h2>
    <ul>
      <li>{t('import.done.categorized', { count: result.categorized })}</li>
      {#if result.duplicates}<li>{t('import.done.duplicates', { count: result.duplicates })}</li>{/if}
      {#if result.skipped}<li>{t('import.done.skipped', { count: result.skipped })}</li>{/if}
    </ul>
    <div class="actions">
      <a class="btn primary" href={`/umsaetze?import=${result.importId}`}>{t('import.done.show')}</a>
      {#if result.imported > result.categorized}
        <a class="btn" href="/umsaetze?kategorie=none">{t('import.done.uncategorized', { count: result.imported - result.categorized })}</a>
        {#if aiReady()}
          <button class="btn" onclick={() => (aiOpen = true)}><Icon name="wand" size={16} />{t('ai.action')}</button>
        {/if}
      {/if}
      <button class="btn ghost" onclick={restart}>{t('import.another')}</button>
    </div>
  </section>
{/if}

<AccountDialog
  bind:open={accountDialog}
  preset={accountPreset}
  onsaved={(a) => {
    run(path, a.id);
  }}
/>

<AiDialog bind:open={aiOpen} />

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
    max-width: 60ch;
  }

  .notice {
    margin-bottom: 14px;
  }

  a.btn {
    text-decoration: none;
  }

  .small {
    height: 30px;
    padding: 0 10px;
    font-size: var(--text-s);
  }

  /* Ablagefläche im Stil eines leeren Kontoauszugs */
  .drop {
    display: grid;
    justify-items: center;
    gap: 6px;
    width: 100%;
    padding: 44px 24px;
    border: 2px dashed var(--line-strong);
    border-radius: var(--radius-l);
    /* Kontoauszugs-Linien, zur Mitte hin ausgeblendet, damit der Text frei steht. */
    background:
      radial-gradient(ellipse 50% 75% at 50% 50%, var(--surface) 45%, transparent 100%),
      repeating-linear-gradient(to bottom, transparent 0 43px, var(--line) 43px 44px),
      var(--surface);
    color: var(--ink);
    font: inherit;
    cursor: pointer;
    transition: border-color 120ms var(--ease), background-color 120ms var(--ease);
  }

  .drop:hover,
  .drop.hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .drop strong {
    font-size: var(--text-l);
  }

  .drop-icon {
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    margin-bottom: 6px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-ink);
  }

  .formats {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 12px;
    margin-top: 18px;
  }

  .formats article {
    padding: 14px 16px;
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .formats h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
    font-size: var(--text-m);
  }

  .formats p {
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .formats .soon {
    opacity: 0.7;
  }

  .badge {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: var(--ink-2);
  }

  .beta {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .history {
    margin-top: 32px;
  }

  .history h2 {
    margin-bottom: 8px;
    font-size: var(--text-m);
  }

  .history ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .history li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .history li > div {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .history li.undone {
    opacity: 0.55;
  }

  .nums {
    color: var(--ink-2);
    white-space: nowrap;
  }

  .summary {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 20px;
    padding: 16px;
    margin-bottom: 14px;
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .file {
    display: flex;
    gap: 12px;
    align-items: center;
    min-width: 0;
  }

  .file div {
    display: grid;
    min-width: 0;
  }

  .file strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file span {
    font-size: var(--text-s);
  }

  .account {
    display: grid;
    gap: 4px;
    font-size: var(--text-xs);
    font-weight: 560;
    color: var(--ink-2);
  }

  .account select {
    min-width: 240px;
  }

  .account em {
    margin-left: 6px;
    font-style: normal;
  }

  .ok {
    color: var(--ok);
  }

  .counts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
  }

  .chip {
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--surface);
    font: inherit;
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .chip.new {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .chip.possible {
    border-color: transparent;
    background: var(--warn-soft);
    color: var(--warn);
  }

  .chip.errors {
    border-color: transparent;
    background: var(--danger-soft);
    color: var(--danger);
    cursor: pointer;
  }

  .mapbtn {
    margin-left: auto;
  }

  .errors-list {
    padding: 10px 14px;
    margin-bottom: 12px;
    border-radius: var(--radius-s);
    background: var(--danger-soft);
    font-size: var(--text-xs);
  }

  .errors-list code {
    font-size: 11px;
    word-break: break-all;
  }

  .mapping {
    padding: 16px;
    margin-bottom: 14px;
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .mapping h2 {
    font-size: var(--text-m);
  }

  .mapping > p {
    margin: 4px 0 12px;
    font-size: var(--text-s);
  }

  .map-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 10px;
  }

  .map-grid label {
    display: grid;
    gap: 4px;
    font-size: var(--text-xs);
    font-weight: 560;
    color: var(--ink-2);
  }

  .map-grid select,
  .map-grid input {
    height: 34px;
    font-size: var(--text-s);
    width: 100%;
  }

  .sample {
    margin-top: 14px;
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
  }

  .sample table {
    border-collapse: collapse;
    font-size: var(--text-xs);
  }

  .sample th,
  .sample td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    text-align: left;
    white-space: nowrap;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sample th {
    background: var(--surface-2);
    color: var(--ink-2);
  }

  .rows {
    max-height: 52vh;
    overflow-y: auto;
    border-radius: var(--radius-m);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .rows[aria-busy='true'] {
    opacity: 0.6;
  }

  .row {
    display: grid;
    grid-template-columns: 24px 92px minmax(0, 1fr) minmax(110px, 180px) 110px 96px;
    align-items: center;
    gap: 10px;
    min-height: 52px;
    padding: 6px 14px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .row:last-child {
    border-bottom: 0;
  }

  .row.duplicate,
  .row.pending {
    color: var(--ink-3);
  }

  .row.duplicate .who,
  .row.pending .who {
    font-weight: 500;
  }

  .row.possible {
    background: color-mix(in srgb, var(--warn-soft) 60%, transparent);
  }

  .row input {
    width: 16px;
    height: 16px;
    accent-color: var(--accent);
  }

  .date {
    color: var(--ink-2);
  }

  .text {
    display: grid;
    min-width: 0;
  }

  .who {
    font-weight: 600;
    font-size: var(--text-m);
  }

  .who,
  .what {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .what {
    color: var(--ink-3);
  }

  .match {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--warn);
    font-size: var(--text-xs);
  }

  .amount {
    text-align: right;
    font-weight: 600;
  }

  .status {
    text-align: right;
  }

  .tag {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: var(--text-xs);
    background: var(--surface-2);
    border: 1px solid var(--line);
    white-space: nowrap;
  }

  .tag.possible {
    background: var(--warn-soft);
    border-color: transparent;
    color: var(--warn);
  }

  .commit {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 16px 0 4px;
    background: linear-gradient(to bottom, transparent, var(--bg) 30%);
  }

  .done {
    display: grid;
    justify-items: start;
    gap: 10px;
    padding: 32px;
    border-radius: var(--radius-l);
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .tick {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--ok) 14%, transparent);
    color: var(--ok);
  }

  .done ul {
    margin: 0;
    padding-left: 20px;
    color: var(--ink-2);
  }

  .done .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 10px;
  }
</style>
