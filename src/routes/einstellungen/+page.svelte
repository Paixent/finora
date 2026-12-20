<script lang="ts">
  import { onMount } from 'svelte';
  import { api, inTauri } from '$lib/api';
  import { app, errorText, methodName, saveConfig } from '$lib/app.svelte';
  import { formatDate, localeNames, t } from '$lib/i18n/index.svelte';
  import { areasOf, swatches, textOf, themeById, themeState } from '$lib/themes.svelte';
  import { i18n } from '$lib/i18n/index.svelte';
  import type { Appearance, Config, SecurityInfo } from '$lib/types';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import AiSettings from '$lib/components/ai/AiSettings.svelte';

  const REPO = 'https://github.com/Paixent/finora';
  const LICENSE = 'https://www.gnu.org/licenses/agpl-3.0.html';

  let security = $state<SecurityInfo | null>(null);
  let saved = $state(false);
  let error = $state<string | null>(null);
  let savedTimer: ReturnType<typeof setTimeout>;

  const config = $derived(app.status?.config);
  const u = $derived(app.update);

  onMount(async () => {
    security = await api.securityInfo().catch(() => null);
  });

  function showSaved() {
    saved = true;
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (saved = false), 1800);
  }

  async function change(patch: Partial<Config>) {
    if (!config) return;
    error = null;
    try {
      await saveConfig({ ...config, ...patch });
      showSaved();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function open(url: string, e: MouseEvent) {
    e.preventDefault();
    if (inTauri) {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } else {
      window.open(url, '_blank', 'noopener');
    }
  }

  const updateText = $derived.by(() => {
    if (!u) return '';
    switch (u.stage) {
      case 'checking':
        return t('update.checking');
      case 'upToDate':
        return t('update.upToDate', { version: u.current });
      case 'available':
        return t('update.available', { version: u.version });
      case 'downloading':
        return t('update.downloadingUnknown', { version: u.version });
      case 'installing':
        return t('update.installing', { version: u.version });
      case 'disabled':
        return t('update.disabled');
      case 'error':
        return u.phase === 'check' ? t('update.checkFailed') : t('update.error');
      default:
        return '';
    }
  });

  // Schnellwahl: App-Themes (mit Farben für hell oder dunkel). Das gewählte ersetzt das
  // oberste App-Theme im Stapel; Teil-Themes (z. B. nur PDF) bleiben, wo sie sind.
  const appThemes = $derived(themeState.catalog.filter((th) => areasOf(th).some((a) => a === 'light' || a === 'dark')));
  const stack = $derived(config?.themes?.length ? config.themes : ['finora-rot']);
  const mainTheme = $derived(stack.find((id) => appThemes.some((th) => th.id === id)) ?? 'finora-rot');

  function pickTheme(id: string) {
    if (id === mainTheme) return;
    const at = stack.indexOf(mainTheme);
    const next = stack.filter((x) => x !== id);
    if (at >= 0) next.splice(next.indexOf(mainTheme), 1, id);
    else next.unshift(id);
    change({ themes: next });
  }

  const cipherVersion = $derived(security?.cipher.split(' ')[0] ?? '');
</script>

<header class="head">
  <h1>{t('settings.title')}</h1>
  <span class="saved" class:show={saved} aria-live="polite">{saved ? t('settings.saved') : ''}</span>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if config}
  <section>
    <h2>{t('settings.section.general')}</h2>
    <div class="row">
      <div class="label">
        <label for="language">{t('settings.language')}</label>
        <InfoTip topic={t('settings.language')} text={t('settings.language.info')} />
      </div>
      <select id="language" value={config.language ?? ''} onchange={(e) => change({ language: e.currentTarget.value || null })}>
        <option value="">{t('settings.language.system')}</option>
        {#each Object.entries(localeNames) as [code, name]}<option value={code}>{name}</option>{/each}
      </select>
    </div>
    <div class="row">
      <div class="label">
        <span id="appearance-label">{t('settings.appearance')}</span>
        <InfoTip topic={t('settings.appearance')} text={t('settings.appearance.info')} />
      </div>
      <div class="segmented" role="radiogroup" aria-labelledby="appearance-label">
        {#each ['system', 'light', 'dark'] as const as option}
          <button
            role="radio"
            aria-checked={config.appearance === option}
            class:active={config.appearance === option}
            onclick={() => change({ appearance: option as Appearance })}>{t(`settings.appearance.${option}`)}</button
          >
        {/each}
      </div>
    </div>
    <div class="row">
      <div class="label">
        <span id="theme-label">{t('settings.theme')}</span>
        <InfoTip topic={t('settings.theme')} text={t('settings.theme.info')} />
      </div>
      <div class="theme-pick">
        <div class="themes" role="radiogroup" aria-labelledby="theme-label">
          {#each appThemes.slice(0, 8) as theme (theme.id)}
            <button
              role="radio"
              aria-checked={mainTheme === theme.id}
              class="theme"
              class:active={mainTheme === theme.id}
              onclick={() => pickTheme(theme.id)}
            >
              <span class="swatch" aria-hidden="true">
                {#each swatches(theme).slice(0, 2) as c}<span style:background={c}></span>{/each}
              </span>
              {textOf(theme.name, i18n.locale)}
            </button>
          {/each}
        </div>
        <p class="muted small">
          {#if stack.length > 1}
            {t('settings.theme.stack', { themes: stack.map((id) => textOf(themeById(id)?.name, i18n.locale) || id).join(' · ') })}
          {/if}
          <a href="/erweiterungen?tab=themes">{t('settings.theme.manage')}</a>
        </p>
      </div>
    </div>
  </section>

  <section>
    <h2>{t('settings.section.updates')}</h2>
    <div class="row">
      <div class="label">
        <label for="auto-update">{t('settings.autoUpdate')}</label>
        <InfoTip topic={t('settings.autoUpdate')} text={t('settings.autoUpdate.info')} />
      </div>
      <input
        id="auto-update"
        class="switch"
        type="checkbox"
        checked={config.autoUpdate}
        onchange={(e) => change({ autoUpdate: e.currentTarget.checked })}
      />
    </div>
    <div class="row">
      <span class="muted status">{updateText}</span>
      <button
        class="btn"
        disabled={u?.stage === 'checking' || u?.stage === 'downloading' || u?.stage === 'installing'}
        onclick={() => api.checkForUpdates()}>{t('settings.checkNow')}</button
      >
    </div>
  </section>

  <section>
    <h2>{t('settings.section.security')}</h2>
    <div class="row">
      <div class="label">
        <label for="auto-lock">{t('settings.autoLock')}</label>
        <InfoTip topic={t('settings.autoLock')} text={t('settings.autoLock.info', { method: methodName() })} />
      </div>
      <select id="auto-lock" value={String(config.autoLockMinutes)} onchange={(e) => change({ autoLockMinutes: Number(e.currentTarget.value) })}>
        <option value="0">{t('settings.autoLock.never')}</option>
        {#each [5, 10, 15, 30, 60] as n}<option value={String(n)}>{t('settings.autoLock.minutes', { n })}</option>{/each}
      </select>
    </div>
    <div class="row">
      <div class="label"><span>{t('settings.security.auth')}</span></div>
      <span class="value">{methodName()}</span>
    </div>
    {#if security}
      <div class="row">
        <div class="label">
          <span>{t('settings.security.cipher')}</span>
          <InfoTip topic={t('settings.security.cipher')} text={t('settings.security.cipher.info')} />
        </div>
        <span class="value">{t('settings.security.cipher.value', { version: cipherVersion })}</span>
      </div>
      <div class="row">
        <div class="label">
          <span>{t('settings.security.keystore')}</span>
          <InfoTip topic={t('settings.security.keystore')} text={t('settings.security.keystore.info')} />
        </div>
        <span class="value">{t(`settings.security.keystore.${security.keystore}`)}</span>
      </div>
      {#if security.createdAt}
        <div class="row">
          <div class="label"><span>{t('settings.security.created')}</span></div>
          <span class="value">{formatDate(security.createdAt)}</span>
        </div>
      {/if}
    {/if}
  </section>

  <AiSettings onsaved={showSaved} onerror={(m) => (error = m)} />

  <section>
    <h2>{t('settings.section.about')}</h2>
    <div class="row">
      <div class="label"><span>{t('settings.about.version')}</span></div>
      <span class="value">{app.status?.version}</span>
    </div>
    <div class="row">
      <div class="label">
        <span>{t('settings.about.dataDir')}</span>
        <InfoTip topic={t('settings.about.dataDir')} text={t('settings.about.dataDir.info')} />
      </div>
      <span class="value path">{app.status?.dataDir}</span>
    </div>
    <div class="row">
      <div class="label"><span>{t('settings.about.license')}</span></div>
      <a class="value" href={LICENSE} onclick={(e) => open(LICENSE, e)}>GNU AGPL-3.0</a>
    </div>
    <div class="row">
      <div class="label"><span>{t('settings.about.source')}</span></div>
      <a class="value" href={REPO} onclick={(e) => open(REPO, e)}>github.com/Paixent/finora</a>
    </div>
  </section>
{/if}

<style>
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 28px;
  }

  .saved {
    font-size: var(--text-s);
    color: var(--ok);
    opacity: 0;
    transition: opacity 200ms var(--ease);
  }

  .saved.show {
    opacity: 1;
  }

  section {
    margin-bottom: 36px;
  }

  h2 {
    margin-bottom: 6px;
    font-size: var(--text-m);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 56px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
  }

  .label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-weight: 540;
  }

  .value {
    color: var(--ink-2);
    text-align: right;
  }

  a.value {
    color: var(--accent);
  }

  .path {
    max-width: 60%;
    font-size: var(--text-s);
    word-break: break-all;
  }

  .status {
    font-size: var(--text-s);
  }

  select {
    min-width: 200px;
  }

  .segmented {
    display: inline-flex;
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

  .theme-pick {
    display: grid;
    gap: 8px;
    justify-items: end;
  }

  .themes {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    max-width: 460px;
  }

  .small {
    margin: 0;
    font-size: var(--text-xs);
    text-align: right;
  }

  .small a {
    margin-left: 6px;
  }

  .theme {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px 0 8px;
    border-radius: var(--radius-s);
    border: 1px solid var(--line-strong);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .theme.active {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .swatch {
    display: grid;
    grid-template-columns: 1fr 1fr;
    width: 20px;
    height: 20px;
    overflow: hidden;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 12%);
    transform: rotate(45deg) scale(1.42);
  }

  .notice {
    margin-bottom: 16px;
  }
</style>
