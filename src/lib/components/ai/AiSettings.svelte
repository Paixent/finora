<!--
  Einstellungen des KI-Modus: Anbieter, Schlüssel, Modell, Verbindungstest und Datenschutz.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { api, asApiError, inTauri } from '$lib/api';
  import { ai, aiKeyLinks, aiModelSuggestions, aiProviders, loadAi, needsKey, providerName, providerShort } from '$lib/ai.svelte';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import type { AiProbe, AiProvider, AiSettings } from '$lib/types';
  import InfoTip from '../InfoTip.svelte';

  let { onsaved, onerror }: { onsaved?: () => void; onerror?: (msg: string | null) => void } = $props();

  const s = $derived(ai.view?.settings);
  const provider = $derived(s?.provider ?? 'claude');

  let keyInput = $state('');
  let editingKey = $state(false);
  let probe = $state<AiProbe | null>(null);
  let probeError = $state<string | null>(null);
  let probing = $state(false);
  let testing = $state(false);
  let testResult = $state<{ ok: boolean; text: string } | null>(null);
  let namesText = $state('');

  onMount(async () => {
    if (!ai.view) await loadAi();
    namesText = ai.view?.settings.privateNames.join('\n') ?? '';
  });

  async function save(patch: Partial<AiSettings>) {
    if (!s) return;
    onerror?.(null);
    try {
      ai.view = await api.saveAiSettings({ ...s, ...patch });
      onsaved?.();
    } catch (e) {
      onerror?.(errorText(e));
    }
  }

  async function saveKey(key: string | null) {
    onerror?.(null);
    try {
      ai.view = await api.saveAiKey(provider, key);
      keyInput = '';
      editingKey = false;
      testResult = null;
      onsaved?.();
    } catch (e) {
      onerror?.(errorText(e));
    }
  }

  async function runProbe(p: AiProvider) {
    if (p !== 'ollama' && p !== 'claude_code') {
      probe = null;
      probeError = null;
      return;
    }
    probing = true;
    probeError = null;
    try {
      probe = await api.aiProbe(p);
    } catch (e) {
      probe = null;
      probeError = errorText(e);
    } finally {
      probing = false;
    }
  }

  // Bei Anbieterwechsel prüfen, ob Ollama bzw. Claude Code erreichbar ist.
  let probedFor = '';
  $effect(() => {
    const key = s?.enabled ? `${provider}|${s.ollamaUrl}|${s.claudeCodePath}` : '';
    if (key && key !== probedFor) {
      probedFor = key;
      testResult = null;
      runProbe(provider);
    }
  });

  async function test() {
    testing = true;
    testResult = null;
    try {
      const r = await api.aiTest();
      const seconds = (r.durationMs / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 });
      testResult = {
        ok: true,
        text: t(r.correct ? 'settings.ai.test.ok' : 'settings.ai.test.odd', { model: r.model || t('settings.ai.model.default'), seconds })
      };
    } catch (e) {
      testResult = { ok: false, text: errorText(asApiError(e)) };
    } finally {
      testing = false;
    }
  }

  function setModel(value: string) {
    if (!s) return;
    const models = { ...s.models, [provider]: value.trim() };
    if (!value.trim()) delete models[provider];
    save({ models });
  }

  function saveNames() {
    const names = namesText
      .split('\n')
      .map((n) => n.trim())
      .filter(Boolean);
    if (s && names.join('\n') !== s.privateNames.join('\n')) save({ privateNames: names });
  }

  async function openLink(url: string, e: MouseEvent) {
    e.preventDefault();
    if (inTauri) {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } else {
      window.open(url, '_blank', 'noopener');
    }
  }

  const modelOptions = $derived(provider === 'ollama' ? (probe?.models ?? []) : aiModelSuggestions[provider]);
  const defaultModel = $derived(ai.view?.defaultModels[provider] ?? '');
</script>

{#if s}
  <section>
    <h2>{t('settings.section.ai')}</h2>
    <p class="intro muted">{t('settings.ai.intro')}</p>

    <div class="row">
      <div class="label">
        <label for="ai-enabled">{t('settings.ai.enabled')}</label>
        <InfoTip topic={t('settings.ai.enabled')} text={t('settings.ai.enabled.info')} />
      </div>
      <input id="ai-enabled" class="switch" type="checkbox" checked={s.enabled} onchange={(e) => save({ enabled: e.currentTarget.checked })} />
    </div>

    {#if s.enabled}
      <div class="row">
        <div class="label">
          <label for="ai-provider">{t('settings.ai.provider')}</label>
          <InfoTip topic={t('settings.ai.provider')} text={t('settings.ai.provider.info')} />
        </div>
        <select id="ai-provider" value={provider} onchange={(e) => save({ provider: e.currentTarget.value as AiProvider })}>
          {#each aiProviders as p}<option value={p}>{providerName(p)}</option>{/each}
        </select>
      </div>
      <p class="hint muted">{t(`settings.ai.about.${provider}`)}</p>

      {#if needsKey(provider)}
        {@const hint = ai.view?.keys[provider]}
        <div class="row">
          <div class="label">
            <label for="ai-key">{t('settings.ai.key')}</label>
            <InfoTip topic={t('settings.ai.key')} text={t('settings.ai.key.info')} />
          </div>
          {#if hint && !editingKey}
            <div class="inline">
              <span class="value">{t('settings.ai.key.saved', { hint })}</span>
              <button class="btn small" onclick={() => (editingKey = true)}>{t('common.change')}</button>
              <button class="btn ghost small" onclick={() => saveKey(null)}>{t('settings.ai.key.remove')}</button>
            </div>
          {:else}
            <form
              class="inline"
              onsubmit={(e) => {
                e.preventDefault();
                if (keyInput.trim()) saveKey(keyInput);
              }}
            >
              <input id="ai-key" type="password" autocomplete="off" spellcheck="false" placeholder={t('settings.ai.key.placeholder')} bind:value={keyInput} />
              <button class="btn small" type="submit" disabled={!keyInput.trim()}>{t('common.save')}</button>
              {#if hint}<button class="btn ghost small" type="button" onclick={() => (editingKey = false)}>{t('common.cancel')}</button>{/if}
            </form>
          {/if}
        </div>
        {#if aiKeyLinks[provider]}
          <p class="hint">
            <a href={aiKeyLinks[provider]} onclick={(e) => openLink(aiKeyLinks[provider]!, e)}>{t('settings.ai.key.get', { provider: providerShort(provider) })}</a>
          </p>
        {/if}
      {/if}

      {#if provider === 'ollama'}
        <div class="row">
          <div class="label">
            <label for="ai-ollama">{t('settings.ai.ollamaUrl')}</label>
            <InfoTip topic={t('settings.ai.ollamaUrl')} text={t('settings.ai.ollamaUrl.info')} />
          </div>
          <input id="ai-ollama" type="url" value={s.ollamaUrl} onchange={(e) => save({ ollamaUrl: e.currentTarget.value })} />
        </div>
      {/if}

      {#if provider === 'claude_code'}
        <div class="row">
          <div class="label">
            <label for="ai-cc">{t('settings.ai.claudeCodePath')}</label>
            <InfoTip topic={t('settings.ai.claudeCodePath')} text={t('settings.ai.claudeCodePath.info')} />
          </div>
          <input id="ai-cc" type="text" spellcheck="false" placeholder={t('settings.ai.claudeCodePath.auto')} value={s.claudeCodePath} onchange={(e) => save({ claudeCodePath: e.currentTarget.value })} />
        </div>
      {/if}

      {#if provider === 'ollama' || provider === 'claude_code'}
        <div class="row">
          <span class="status" class:ok={!!probe} class:bad={!!probeError}>
            {#if probing}
              {t('settings.ai.probe.checking')}
            {:else if probe && provider === 'claude_code'}
              {t('settings.ai.probe.claudeCode', { detail: probe.detail ?? '' })}
            {:else if probe}
              {probe.models.length ? t('settings.ai.probe.ollama', { count: probe.models.length }) : t('settings.ai.probe.ollamaEmpty')}
            {:else if probeError}
              {probeError}
            {/if}
          </span>
          <button class="btn small" disabled={probing} onclick={() => runProbe(provider)}>{t('settings.ai.probe.again')}</button>
        </div>
      {/if}

      <div class="row">
        <div class="label">
          <label for="ai-model">{t('settings.ai.model')}</label>
          <InfoTip topic={t('settings.ai.model')} text={t(`settings.ai.model.info.${provider}`)} />
        </div>
        <input
          id="ai-model"
          type="text"
          list="ai-models"
          spellcheck="false"
          placeholder={defaultModel || t('settings.ai.model.default')}
          value={s.models[provider] ?? ''}
          onchange={(e) => setModel(e.currentTarget.value)}
        />
        <datalist id="ai-models">
          {#each modelOptions as m}<option value={m}></option>{/each}
        </datalist>
      </div>

      <div class="row">
        <span class="status" class:ok={testResult?.ok} class:bad={testResult && !testResult.ok}>
          {testResult?.text ?? t('settings.ai.test.hint')}
        </span>
        <button class="btn small" disabled={testing || (needsKey(provider) && !ai.view?.keys[provider])} onclick={test}>
          {testing ? t('settings.ai.test.running') : t('settings.ai.test')}
        </button>
      </div>

      <h3>{t('settings.ai.privacy')}</h3>
      <p class="hint muted">{provider === 'ollama' ? t('settings.ai.privacy.local') : t('settings.ai.privacy.cloud', { provider: providerShort(provider) })}</p>
      <div class="row">
        <div class="label">
          <label for="ai-people">{t('settings.ai.hidePeople')}</label>
          <InfoTip topic={t('settings.ai.hidePeople')} text={t('settings.ai.hidePeople.info')} />
        </div>
        <input id="ai-people" class="switch" type="checkbox" checked={s.hidePeople} onchange={(e) => save({ hidePeople: e.currentTarget.checked })} />
      </div>
      <div class="row">
        <div class="label">
          <label for="ai-amounts">{t('settings.ai.sendAmounts')}</label>
          <InfoTip topic={t('settings.ai.sendAmounts')} text={t('settings.ai.sendAmounts.info')} />
        </div>
        <input id="ai-amounts" class="switch" type="checkbox" checked={s.sendAmounts} onchange={(e) => save({ sendAmounts: e.currentTarget.checked })} />
      </div>
      <div class="row">
        <div class="label">
          <label for="ai-learn">{t('settings.ai.learn')}</label>
          <InfoTip topic={t('settings.ai.learn')} text={t('settings.ai.learn.info')} />
        </div>
        <input id="ai-learn" class="switch" type="checkbox" checked={s.learn} onchange={(e) => save({ learn: e.currentTarget.checked })} />
      </div>
      <div class="row top">
        <div class="label">
          <label for="ai-names">{t('settings.ai.privateNames')}</label>
          <InfoTip topic={t('settings.ai.privateNames')} text={t('settings.ai.privateNames.info')} />
        </div>
        <textarea id="ai-names" rows="3" spellcheck="false" placeholder={t('settings.ai.privateNames.placeholder')} bind:value={namesText} onblur={saveNames}></textarea>
      </div>
    {/if}
  </section>
{/if}

<style>
  section {
    margin-bottom: 36px;
  }

  h2 {
    margin-bottom: 6px;
    font-size: var(--text-m);
  }

  h3 {
    margin: 22px 0 2px;
    font-size: var(--text-s);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-2);
  }

  .intro {
    max-width: 62ch;
    margin-bottom: 4px;
    font-size: var(--text-s);
  }

  .hint {
    margin: 6px 0 4px;
    font-size: var(--text-s);
    max-width: 66ch;
  }

  .hint a {
    color: var(--accent);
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

  .row.top {
    align-items: flex-start;
  }

  .label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-weight: 540;
    flex-shrink: 0;
  }

  .value {
    color: var(--ink-2);
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  input[type='password'],
  input[type='text'],
  input[type='url'],
  select,
  textarea {
    width: 300px;
  }

  textarea {
    resize: vertical;
    font: inherit;
  }

  .status {
    font-size: var(--text-s);
    color: var(--ink-2);
    max-width: 70%;
  }

  .status.ok {
    color: var(--ok);
  }

  .status.bad {
    color: var(--danger);
  }

  .small {
    height: 32px;
    padding: 0 12px;
    font-size: var(--text-s);
  }
</style>
