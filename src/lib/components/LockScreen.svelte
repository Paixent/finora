<!-- Sperrbildschirm: Entsperren mit Windows Hello / Touch ID, Wiederherstellungsschlüssel oder Neubeginn. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { api, asApiError } from '$lib/api';
  import { app, authReason, errorText, methodName, refreshStatus } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';
  import SplitScreen from './SplitScreen.svelte';

  let mode = $state<'unlock' | 'recovery' | 'reset'>('unlock');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let code = $state('');
  let understood = $state(false);
  let resetDone = $state<string | null>(null);

  const systemAuth = $derived(app.status?.config.authMode === 'system');
  const icon = $derived(
    !systemAuth ? 'lock' : app.status?.auth.method === 'touch_id' ? 'fingerprint' : app.status?.auth.method === 'windows_hello' ? 'face' : 'lock'
  );

  async function unlock() {
    busy = true;
    error = null;
    try {
      await api.unlock(authReason('unlock'));
      await refreshStatus();
    } catch (e) {
      const err = asApiError(e);
      error = errorText(err);
      if (err.code === 'key_missing') mode = 'recovery';
    } finally {
      busy = false;
    }
  }

  async function unlockWithRecovery(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await api.unlockWithRecovery(code);
      code = '';
      await refreshStatus();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function reset() {
    busy = true;
    error = null;
    try {
      resetDone = await api.resetVault();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function show(next: typeof mode) {
    mode = next;
    error = null;
  }

  onMount(() => {
    // Direkt nach dem Start einmal automatisch fragen, nach einer Sperre nicht.
    if (app.autoPrompt && systemAuth) {
      app.autoPrompt = false;
      unlock();
    }
  });
</script>

<SplitScreen>
  {#if mode === 'unlock'}
    <div class="badge"><Icon name="lock" size={22} /></div>
    <h1>{t('lock.title')}</h1>
    <p class="lead">
      {systemAuth ? t('lock.text', { method: methodName() }) : t('lock.textNone')}
    </p>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
    <button class="btn primary large wide" disabled={busy} onclick={unlock}>
      <Icon name={icon} size={20} />
      {busy && systemAuth ? t('lock.waiting', { method: methodName() }) : t('lock.button')}
    </button>
    <div class="links">
      <button class="link-btn" onclick={() => show('recovery')}>{t('lock.useRecovery')}</button>
    </div>
  {:else if mode === 'recovery'}
    <div class="badge"><Icon name="key" size={22} /></div>
    <h1>{t('lock.recovery.title')}</h1>
    <p class="lead">{t('lock.recovery.text')}</p>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
    <form onsubmit={unlockWithRecovery}>
      <label class="field">
        <span>{t('lock.recovery.label')}</span>
        <textarea
          rows="3"
          bind:value={code}
          spellcheck="false"
          autocomplete="off"
          placeholder="XXXXX-XXXXX-XXXXX-…"
        ></textarea>
      </label>
      <button class="btn primary large wide" type="submit" disabled={busy || code.trim().length < 10}>
        {t('lock.recovery.submit')}
      </button>
    </form>
    <div class="links">
      <button class="link-btn" onclick={() => show('unlock')}>{t('lock.back')}</button>
      <button class="link-btn" onclick={() => show('reset')}>{t('lock.reset.link')}</button>
    </div>
  {:else}
    <h1>{t('lock.reset.title')}</h1>
    {#if resetDone}
      <p class="notice">{t('lock.reset.done', { file: resetDone })}</p>
      <button class="btn primary large wide" onclick={() => refreshStatus()}>{t('setup.welcome.title')}</button>
    {:else}
      <p class="lead">{t('lock.reset.text')}</p>
      {#if error}<p class="notice error" role="alert">{error}</p>{/if}
      <label class="check understood">
        <input type="checkbox" bind:checked={understood} />
        <span>{t('lock.reset.confirm')}</span>
      </label>
      <button class="btn danger large wide" disabled={!understood || busy} onclick={reset}>
        {t('lock.reset.button')}
      </button>
      <div class="links">
        <button class="link-btn" onclick={() => show('recovery')}>{t('lock.back')}</button>
      </div>
    {/if}
  {/if}
</SplitScreen>

<style>
  .badge {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    margin-bottom: 20px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }

  h1 {
    margin-bottom: 10px;
  }

  .lead {
    color: var(--ink-2);
    margin-bottom: 24px;
  }

  .wide {
    width: 100%;
  }

  .notice {
    margin-bottom: 14px;
  }

  .links {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    margin-top: 18px;
    font-size: var(--text-s);
  }

  .field {
    display: grid;
    gap: 6px;
    margin-bottom: 14px;
    font-size: var(--text-s);
    font-weight: 560;
  }

  textarea {
    font-family: 'Cascadia Mono', 'SF Mono', Consolas, Menlo, monospace;
    font-size: var(--text-m);
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  .understood {
    margin: 8px 0 18px;
  }
</style>
