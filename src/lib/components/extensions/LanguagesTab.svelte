<!--
  Sprachen: mitgelieferte (Englisch, Deutsch) und installierte, mit Anteil der
  übersetzten Texte. Neue Sprachen per KI, Kopier-Prompt, Datei oder Marketplace.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { api, chooseFile, chooseSavePath } from '$lib/api';
  import { app, applyConfig, errorText, saveConfig } from '$lib/app.svelte';
  import { builtinLocales, i18n, localeNames, locales, registerLocales, t } from '$lib/i18n/index.svelte';
  import type { LocaleInfo, LocaleSummary } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import InfoTip from '../InfoTip.svelte';
  import LanguageDialog from './LanguageDialog.svelte';

  const config = $derived(app.status?.config);
  const total = Object.keys(locales.en).length;

  let installed = $state<LocaleInfo[]>([]);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let dialogOpen = $state(false);
  let initial = $state<LocaleSummary | null>(null);
  let importPath = $state<string | null>(null);
  let removing = $state<LocaleInfo | null>(null);
  let removeOpen = $state(false);
  let lastInstalled = $state<string | null>(null);

  async function refresh() {
    try {
      installed = await api.locales();
      registerLocales(installed);
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(refresh);

  const rows = $derived([
    ...builtinLocales.map((code) => ({
      code,
      name: localeNames[code] ?? code,
      builtin: true,
      percent: 100,
      version: null as string | null,
      author: 'Finora',
      info: null as LocaleInfo | null
    })),
    ...installed.map((l) => ({
      code: l.code,
      name: l.name,
      builtin: false,
      percent: Math.round((l.translated / Math.max(1, l.total)) * 100),
      version: l.version,
      author: l.author,
      info: l as LocaleInfo | null
    }))
  ]);

  async function use(code: string | null) {
    if (!config) return;
    try {
      await saveConfig({ ...config, language: code });
    } catch (e) {
      error = errorText(e);
    }
  }

  function create() {
    initial = null;
    importPath = null;
    dialogOpen = true;
  }

  async function importFile() {
    error = null;
    const path = await chooseFile(t('langs.file'), ['json']);
    if (!path) return;
    try {
      initial = await api.localeCheckFile(path);
      importPath = path;
      dialogOpen = true;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function installedNow(code: string, name: string) {
    await refresh();
    notice = t('langs.installed', { name });
    lastInstalled = code;
  }

  async function exportLocale(code: string) {
    error = null;
    const path = await chooseSavePath(`${code}.json`, t('langs.file'), ['json']);
    if (!path) return;
    try {
      await api.localeExport(code, path.toLowerCase().endsWith('.json') ? path : `${path}.json`);
      notice = t('langs.exported');
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove() {
    if (!removing) return;
    try {
      const next = await api.localeRemove(removing.code);
      if (app.status) app.status.config = next;
      await refresh();
      applyConfig(next);
      notice = t('langs.removed', { name: removing.name });
    } catch (e) {
      error = errorText(e);
    } finally {
      removeOpen = false;
    }
  }
</script>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}
  <p class="notice ok" role="status">
    <Icon name="check" size={16} />{notice}
    {#if lastInstalled && config?.language !== lastInstalled}
      <button class="link-btn" onclick={() => use(lastInstalled)}>{t('langs.useNow')}</button>
    {/if}
  </p>
{/if}

<section class="ext-section" aria-labelledby="langs-title">
  <div class="ext-section-head">
    <h2 id="langs-title">
      {t('langs.title')}
      <InfoTip topic={t('langs.title')} text={t('langs.info')} />
    </h2>
    <div class="ext-actions">
      <button class="btn" onclick={importFile}><Icon name="upload" size={16} />{t('langs.import')}</button>
      <button class="btn primary" onclick={create}><Icon name="plus" size={16} />{t('langs.create')}</button>
    </div>
  </div>

  <ul class="langs">
    {#each rows as r (r.code)}
      {@const current = (config?.language ?? null) === r.code || (!config?.language && i18n.locale === r.code)}
      <li>
        <span class="code" aria-hidden="true">{r.code.toUpperCase()}</span>
        <span class="info">
          <strong>{r.name}</strong>
          <span class="ext-meta">
            {r.builtin ? t('langs.builtin') : t('langs.byAuthor', { author: r.author ?? '–' })}{#if r.version} · v{r.version}{/if}
          </span>
        </span>
        <span class="cover" title={t('langs.coverage', { percent: r.percent })}>
          <span class="bar"><span style:width={`${r.percent}%`}></span></span>
          <span class="ext-meta">{r.percent} %</span>
        </span>
        <span class="tools">
          {#if current}
            <span class="chip accent">{config?.language ? t('langs.current') : t('langs.currentSystem')}</span>
          {:else}
            <button class="btn small" onclick={() => use(r.code)}>{t('langs.use')}</button>
          {/if}
          {#if r.code !== 'de'}
            <button class="ext-icon-btn" aria-label={r.code === 'en' ? t('langs.template') : t('langs.export', { name: r.name })} title={r.code === 'en' ? t('langs.template') : t('langs.export', { name: r.name })} onclick={() => exportLocale(r.code)}><Icon name="download" size={16} /></button>
          {/if}
          {#if r.info}
            <button class="ext-icon-btn danger" aria-label={t('langs.remove', { name: r.name })} onclick={() => ((removing = r.info), (removeOpen = true))}><Icon name="trash" size={16} /></button>
          {/if}
        </span>
      </li>
    {/each}
  </ul>
  {#if config?.language}
    <p class="system"><button class="link-btn" onclick={() => use(null)}>{t('langs.useSystem')}</button></p>
  {/if}
</section>

<p class="ext-hint"><Icon name="info" size={16} />{t('langs.hint', { total: new Intl.NumberFormat(i18n.locale).format(total) })}</p>

<LanguageDialog bind:open={dialogOpen} {initial} path={importPath} oninstalled={installedNow} />

<Dialog bind:open={removeOpen} title={t('langs.remove.title')}>
  <p>{t('langs.remove.text', { name: removing?.name ?? '' })}</p>
  {#snippet footer()}
    <button class="btn" onclick={() => (removeOpen = false)}>{t('common.cancel')}</button>
    <button class="btn danger" onclick={remove}>{t('common.delete')}</button>
  {/snippet}
</Dialog>

<style>
  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 16px;
  }

  .notice.ok {
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    border-color: transparent;
    color: var(--ink);
  }

  .notice.ok :global(svg) {
    color: var(--ok);
  }

  .langs {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .langs li {
    display: grid;
    grid-template-columns: auto 1fr 160px auto;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
  }

  .langs li + li {
    border-top: 1px solid var(--line);
  }

  .code {
    display: grid;
    place-items: center;
    min-width: 40px;
    height: 28px;
    padding: 0 6px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--text-xs);
    font-weight: 700;
    letter-spacing: 0.04em;
    color: var(--ink-2);
  }

  .info {
    display: grid;
    min-width: 0;
  }

  .cover {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 8px;
  }

  .bar {
    position: relative;
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }

  .bar span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 3px;
    background: var(--ok);
  }

  .tools {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    min-width: 170px;
  }

  .system {
    margin: 10px 0 0;
    font-size: var(--text-s);
  }
</style>
