<!--
  Neues Theme: per KI aus einer Beschreibung, per Kopier-Prompt für einen beliebigen
  KI-Chat oder aus einer Datei. Vor dem Installieren gibt es eine Live-Vorschau.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api, copyText } from '$lib/api';
  import { aiReady } from '$lib/ai.svelte';
  import { errorText } from '$lib/app.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { areasOf, previewTheme, swatches, textOf, themeState } from '$lib/themes.svelte';
  import type { ThemePreview } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    initial = null,
    base = null,
    oninstalled
  }: {
    open?: boolean;
    /** Vorschau aus einer Datei (Import) */
    initial?: ThemePreview | null;
    /** Vorhandenes Theme als Ausgangspunkt */
    base?: string | null;
    oninstalled: (id: string, activate: boolean) => void;
  } = $props();

  let description = $state('');
  let from = $state<string>('');
  let answer = $state('');
  let preview = $state<ThemePreview | null>(null);
  let source = $state<'file' | 'text' | 'ai'>('text');
  let busy = $state<'ai' | 'copy' | 'check' | 'install' | null>(null);
  let copied = $state(false);
  let error = $state<string | null>(null);
  let live = $state(true);

  $effect(() => {
    if (open) {
      preview = initial;
      source = initial ? 'file' : 'text';
      from = base ?? '';
      description = '';
      answer = '';
      error = null;
      copied = false;
      live = true;
    }
  });

  // Live-Vorschau: das Theme liegt probeweise ganz oben, solange der Dialog offen ist.
  $effect(() => {
    const next = open && preview && live ? preview.theme : null;
    untrack(() => previewTheme(next));
  });

  async function generate() {
    busy = 'ai';
    error = null;
    try {
      preview = await api.themeGenerate(description, from || null, i18n.locale);
      source = 'ai';
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function copyPrompt() {
    busy = 'copy';
    error = null;
    try {
      await copyText(await api.themePrompt(description || '-', from || null, i18n.locale));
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
      preview = await api.themeCheck(answer);
      source = 'text';
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function install(activate: boolean) {
    if (!preview) return;
    busy = 'install';
    error = null;
    try {
      const theme = await api.themeInstall(preview.json, source);
      previewTheme(null);
      oninstalled(theme.id, activate);
      open = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  const areaLabel = (a: string) => t(`themes.area.${a}`);
</script>

<Dialog bind:open title={preview ? t('themes.dialog.preview') : t('themes.dialog.title')} wide onclose={() => previewTheme(null)}>
  {#if error}<p class="notice error" role="alert">{error}</p>{/if}

  {#if preview}
    <div class="preview">
      <div class="swatches" aria-hidden="true">
        {#each swatches(preview.theme) as c}<span style:background={c}></span>{/each}
      </div>
      <div>
        <h3>{textOf(preview.theme.name, i18n.locale)}</h3>
        {#if preview.theme.description}<p class="muted">{textOf(preview.theme.description, i18n.locale)}</p>{/if}
        <div class="chips">
          {#each areasOf(preview.theme) as a}<span class="chip">{areaLabel(a)}</span>{/each}
          <span class="chip">v{preview.theme.version}</span>
          {#if preview.installed}<span class="chip warn">{t('themes.dialog.replaces', { version: preview.installed })}</span>{/if}
        </div>
      </div>
    </div>
    {#if preview.dropped.length}
      <p class="notice warn">{t('themes.dialog.dropped', { list: preview.dropped.slice(0, 8).join(', ') })}</p>
    {/if}
    <label class="check live">
      <input type="checkbox" bind:checked={live} />
      <span>{t('themes.dialog.live')}</span>
    </label>
  {:else}
    <div class="ext-field">
      <label for="theme-desc">{t('themes.dialog.describe')}</label>
      <textarea id="theme-desc" rows="3" maxlength="2000" placeholder={t('themes.dialog.describe.placeholder')} bind:value={description}></textarea>
    </div>
    <div class="ext-field">
      <label for="theme-base">{t('themes.dialog.base')}</label>
      <select id="theme-base" bind:value={from}>
        <option value="">{t('themes.dialog.base.none')}</option>
        {#each themeState.catalog as th (th.id)}<option value={th.id}>{textOf(th.name, i18n.locale)}</option>{/each}
      </select>
    </div>

    <div class="ways">
      <div class="way">
        <h3><Icon name="wand" size={16} />{t('themes.dialog.ai')}</h3>
        <p class="muted">{aiReady() ? t('themes.dialog.ai.text') : t('themes.dialog.ai.off')}</p>
        <div class="row">
          <button class="btn primary" disabled={!aiReady() || !description.trim() || busy !== null} onclick={generate}>
            {busy === 'ai' ? t('themes.dialog.ai.busy') : t('themes.dialog.ai.button')}
          </button>
          <InfoTip topic={t('themes.dialog.ai')} text={t('themes.dialog.ai.privacy')} />
        </div>
      </div>
      <div class="way">
        <h3><Icon name="copy" size={16} />{t('themes.dialog.prompt')}</h3>
        <p class="muted">{t('themes.dialog.prompt.text')}</p>
        <button class="btn" disabled={busy !== null} onclick={copyPrompt}>
          <Icon name={copied ? 'check' : 'copy'} size={16} />{copied ? t('themes.dialog.prompt.copied') : t('themes.dialog.prompt.button')}
        </button>
        <div class="ext-field paste">
          <label for="theme-answer">{t('themes.dialog.paste')}</label>
          <textarea id="theme-answer" rows="4" spellcheck="false" placeholder={'{ "type": "finora-theme", … }'} bind:value={answer}></textarea>
        </div>
        <button class="btn" disabled={!answer.trim() || busy !== null} onclick={check}>{t('themes.dialog.check')}</button>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    {#if preview}
      {#if !initial}<button class="btn ghost" onclick={() => (preview = null)}>{t('common.back')}</button>{/if}
      <button class="btn" disabled={busy !== null} onclick={() => install(false)}>{t('themes.dialog.install')}</button>
      <button class="btn primary" disabled={busy !== null} onclick={() => install(true)}>{t('themes.dialog.installActivate')}</button>
    {:else}
      <button class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .preview {
    display: grid;
    grid-template-columns: 160px 1fr;
    gap: 18px;
    align-items: start;
    margin-bottom: 16px;
  }

  .preview .swatches {
    height: 96px;
  }

  .preview h3 {
    font-size: var(--text-l);
  }

  .preview p {
    margin: 4px 0 10px;
    font-size: var(--text-s);
  }

  .live {
    font-size: var(--text-s);
  }

  .ways {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    margin-top: 4px;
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

  .notice {
    margin-bottom: 14px;
  }

  @media (max-width: 760px) {
    .ways {
      grid-template-columns: 1fr;
    }
  }
</style>
