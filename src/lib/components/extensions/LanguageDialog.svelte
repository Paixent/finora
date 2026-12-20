<!--
  Neue Sprache: die eingestellte KI übersetzt alle Texte, oder ein Kopier-Prompt für
  einen beliebigen KI-Chat. Fehlende oder fehlerhafte Texte bleiben englisch.
-->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api, copyText, onLocaleProgress } from '$lib/api';
  import { aiReady } from '$lib/ai.svelte';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import type { LocaleSummary } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    initial = null,
    path = null,
    oninstalled
  }: {
    open?: boolean;
    /** Prüfergebnis einer Datei (Import) */
    initial?: LocaleSummary | null;
    path?: string | null;
    oninstalled: (code: string, name: string) => void;
  } = $props();

  // Häufige Sprachen als Vorschlag (Name in der Sprache selbst).
  const SUGGESTIONS: [string, string][] = [
    ['fr', 'Français'],
    ['es', 'Español'],
    ['it', 'Italiano'],
    ['nl', 'Nederlands'],
    ['pl', 'Polski'],
    ['pt', 'Português'],
    ['tr', 'Türkçe'],
    ['uk', 'Українська'],
    ['ru', 'Русский'],
    ['cs', 'Čeština'],
    ['sv', 'Svenska'],
    ['da', 'Dansk'],
    ['hr', 'Hrvatski'],
    ['ro', 'Română'],
    ['el', 'Ελληνικά']
  ];

  let code = $state('');
  let name = $state('');
  let answer = $state('');
  let summary = $state<LocaleSummary | null>(null);
  let busy = $state<'ai' | 'copy' | 'check' | 'install' | null>(null);
  let progress = $state<{ done: number; total: number } | null>(null);
  let copied = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    if (open) {
      summary = initial;
      code = '';
      name = '';
      answer = '';
      error = null;
      copied = false;
      progress = null;
    }
  });

  const unlisten = onLocaleProgress((p) => (progress = p));
  onDestroy(() => unlisten.then((f) => f()));

  const validCode = $derived(/^[a-z]{2,3}(-[a-z0-9]{2,8})?$/.test(code.trim().toLowerCase()));
  const ready = $derived(validCode && name.trim().length > 0);

  function pick(c: string, n: string) {
    code = c;
    name = n;
  }

  async function generate() {
    busy = 'ai';
    error = null;
    progress = { done: 0, total: 1 };
    try {
      const s = await api.localeGenerate(code.trim().toLowerCase(), name.trim());
      oninstalled(s.code, s.name);
      summary = s;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
      progress = null;
    }
  }

  async function copyPrompt() {
    busy = 'copy';
    error = null;
    try {
      await copyText(await api.localePrompt(code.trim().toLowerCase(), name.trim()));
      copied = true;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function check() {
    busy = 'check';
    error = null;
    try {
      summary = await api.localeCheck(answer, code.trim().toLowerCase());
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function install() {
    if (!summary) return;
    busy = 'install';
    error = null;
    try {
      const l = path ? await api.localeInstallFile(path) : await api.localeInstall(answer, summary.code);
      oninstalled(l.code, l.name);
      open = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  const percent = (s: LocaleSummary) => Math.round((s.translated / Math.max(1, s.total)) * 100);
  // Fertig per KI: schon installiert, nur noch Ergebnis zeigen.
  const done = $derived(!!summary && !initial && !answer && busy === null);
</script>

<Dialog bind:open title={t('langs.dialog.title')} wide>
  {#if error}<p class="notice error" role="alert">{error}</p>{/if}

  {#if summary}
    <div class="result">
      <span class="big">{percent(summary)} %</span>
      <div>
        <h3>{summary.name} <span class="muted">({summary.code})</span></h3>
        <p class="muted">{t('langs.dialog.coverage', { translated: summary.translated, total: summary.total })}</p>
        <div class="bar"><span style:width={`${percent(summary)}%`}></span></div>
      </div>
    </div>
    {#if summary.report.placeholders.length}
      <p class="notice warn">{t('langs.dialog.placeholders', { count: summary.report.placeholders.length })}</p>
    {/if}
    {#if summary.report.missing > 0}
      <p class="muted small">{t('langs.dialog.missing', { count: summary.report.missing })}</p>
    {/if}
    {#if summary.previous}<p class="muted small">{t('langs.dialog.replaces', { version: summary.previous })}</p>{/if}
    {#if done}<p class="notice ok" role="status"><Icon name="check" size={16} />{t('langs.dialog.done')}</p>{/if}
  {:else}
    <div class="pick">
      <div class="ext-field">
        <label for="lang-name">{t('langs.dialog.name')}</label>
        <input id="lang-name" type="text" maxlength="40" placeholder="Français" bind:value={name} />
      </div>
      <div class="ext-field">
        <label for="lang-code">{t('langs.dialog.code')}</label>
        <input id="lang-code" type="text" maxlength="12" placeholder="fr" bind:value={code} aria-invalid={code !== '' && !validCode} />
        <small>{t('langs.dialog.code.hint')}</small>
      </div>
    </div>
    <div class="chips suggestions">
      {#each SUGGESTIONS as [c, n]}
        <button class="chip" class:accent={code === c} onclick={() => pick(c, n)}>{n}</button>
      {/each}
    </div>

    <div class="ways">
      <div class="way">
        <h3><Icon name="wand" size={16} />{t('langs.dialog.ai')}</h3>
        <p class="muted">{aiReady() ? t('langs.dialog.ai.text') : t('langs.dialog.ai.off')}</p>
        {#if busy === 'ai' && progress}
          <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={progress.total} aria-valuenow={progress.done}>
            <span style:width={`${(progress.done / Math.max(1, progress.total)) * 100}%`}></span>
          </div>
          <p class="muted small">{t('langs.dialog.ai.progress', { done: progress.done, total: progress.total })}</p>
        {/if}
        <div class="row">
          <button class="btn primary" disabled={!aiReady() || !ready || busy !== null} onclick={generate}>
            {busy === 'ai' ? t('langs.dialog.ai.busy') : t('langs.dialog.ai.button')}
          </button>
          <InfoTip topic={t('langs.dialog.ai')} text={t('langs.dialog.ai.privacy')} />
        </div>
      </div>
      <div class="way">
        <h3><Icon name="copy" size={16} />{t('langs.dialog.prompt')}</h3>
        <p class="muted">{t('langs.dialog.prompt.text')}</p>
        <button class="btn" disabled={!ready || busy !== null} onclick={copyPrompt}>
          <Icon name={copied ? 'check' : 'copy'} size={16} />{copied ? t('langs.dialog.prompt.copied') : t('langs.dialog.prompt.button')}
        </button>
        <div class="ext-field paste">
          <label for="lang-answer">{t('langs.dialog.paste')}</label>
          <textarea id="lang-answer" rows="4" spellcheck="false" placeholder={'{ "meta.language": "…", … }'} bind:value={answer}></textarea>
        </div>
        <button class="btn" disabled={!answer.trim() || !validCode || busy !== null} onclick={check}>{t('langs.dialog.check')}</button>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    {#if summary && !done}
      {#if !initial}<button class="btn ghost" onclick={() => (summary = null)}>{t('common.back')}</button>{/if}
      <button class="btn primary" disabled={busy !== null} onclick={install}>{t('langs.dialog.install')}</button>
    {:else}
      <button class="btn" onclick={() => (open = false)}>{done ? t('common.done') : t('common.cancel')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .pick {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 14px;
  }

  .suggestions {
    margin: -4px 0 16px;
  }

  .suggestions .chip {
    cursor: pointer;
    font: inherit;
    font-size: var(--text-xs);
  }

  .ways {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .way {
    display: grid;
    align-content: start;
    justify-items: start;
    gap: 10px;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface-2);
  }

  .way h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--text-m);
  }

  .way p {
    margin: 0;
    font-size: var(--text-s);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .paste {
    width: 100%;
    margin: 6px 0 0;
  }

  .paste textarea {
    font-family: ui-monospace, 'Cascadia Code', Menlo, monospace;
    font-size: var(--text-xs);
  }

  .bar {
    position: relative;
    width: 100%;
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }

  .bar span {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--accent);
    border-radius: 4px;
    transition: width 0.3s var(--ease);
  }

  .result {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 18px;
    align-items: center;
    margin-bottom: 14px;
  }

  .result .big {
    font-size: var(--text-3xl);
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--accent);
  }

  .result h3 {
    font-size: var(--text-l);
  }

  .result p {
    margin: 2px 0 8px;
    font-size: var(--text-s);
  }

  .small {
    font-size: var(--text-xs);
  }

  .notice {
    margin-bottom: 12px;
  }

  .notice.ok {
    display: flex;
    gap: 8px;
    align-items: center;
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    border-color: transparent;
  }

  .notice.ok :global(svg) {
    color: var(--ok);
  }

  @media (max-width: 760px) {
    .ways,
    .pick {
      grid-template-columns: 1fr;
    }
  }
</style>
