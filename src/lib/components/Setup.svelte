<!-- Ersteinrichtung: Schutz wählen, Datenbank anlegen, Wiederherstellungsschlüssel sichern. -->
<script lang="ts">
  import { api } from '$lib/api';
  import { chooseSavePath } from '$lib/api';
  import { app, authReason, errorText, refreshStatus } from '$lib/app.svelte';
  import { formatDate, t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';
  import RecoveryKey from './RecoveryKey.svelte';
  import SplitScreen from './SplitScreen.svelte';

  let step = $state<'choose' | 'working' | 'recovery'>('choose');
  let error = $state<string | null>(null);
  let checking = $state(false);
  let recoveryKey = $state('');
  let copied = $state(false);
  let saved = $state(false);
  let confirmed = $state(false);

  const auth = $derived(app.status?.auth);
  const method = $derived(auth ? t(`auth.method.${auth.method === 'none' ? 'windows_hello' : auth.method}`) : '');
  const icon = $derived(auth?.method === 'touch_id' ? 'fingerprint' : auth?.method === 'windows_hello' ? 'face' : 'lock');

  async function create(useSystemAuth: boolean) {
    error = null;
    step = 'working';
    try {
      const res = await api.setupVault(authReason('setup'), useSystemAuth);
      recoveryKey = res.recoveryKey;
      step = 'recovery';
    } catch (e) {
      error = errorText(e);
      step = 'choose';
    }
  }

  async function recheck() {
    checking = true;
    try {
      await refreshStatus();
    } finally {
      checking = false;
    }
  }

  async function copy() {
    await navigator.clipboard.writeText(recoveryKey);
    copied = true;
    api.logEvent('info', 'security', 'security.recovery_key_copied');
    setTimeout(() => (copied = false), 2500);
  }

  async function saveFile() {
    const path = await chooseSavePath(t('recovery.file.name'), 'Text', ['txt']);
    if (!path) return;
    const contents = t('recovery.file.text', { key: recoveryKey, date: formatDate(new Date().toISOString()) });
    try {
      await api.saveRecoveryFile(path, contents);
      saved = true;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function finish() {
    recoveryKey = '';
    await refreshStatus();
  }
</script>

<SplitScreen>
  {#if step === 'recovery'}
    <h1>{t('setup.recovery.title')}</h1>
    <p class="lead">{t('setup.recovery.text')}</p>
    <RecoveryKey value={recoveryKey} />
    <div class="row">
      <button class="btn" onclick={copy}>
        <Icon name={copied ? 'check' : 'copy'} size={16} />
        {copied ? t('setup.recovery.copied') : t('setup.recovery.copy')}
      </button>
      <button class="btn" onclick={saveFile}>
        <Icon name={saved ? 'check' : 'file'} size={16} />
        {saved ? t('setup.recovery.saved') : t('setup.recovery.save')}
      </button>
    </div>
    <p class="hint muted">{t('setup.recovery.hint')}</p>
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
    <label class="check confirm">
      <input type="checkbox" bind:checked={confirmed} />
      <span>{t('setup.recovery.confirm')}</span>
    </label>
    <button class="btn primary large wide" disabled={!confirmed} onclick={finish}>
      {t('setup.recovery.done')}
    </button>
  {:else}
    <h1>{t('setup.welcome.title')}</h1>
    <p class="lead">{t('setup.welcome.text')}</p>

    {#if auth?.available}
      <section class="option">
        <h2>{t('setup.protect.title', { method })}</h2>
        <p class="muted">{t('setup.protect.text', { method })}</p>
      </section>
      {#if error}<p class="notice error" role="alert">{error}</p>{/if}
      <button class="btn primary large wide" disabled={step === 'working'} onclick={() => create(true)}>
        <Icon name={icon} size={20} />
        {step === 'working' ? t('setup.working') : t('setup.protect.button', { method })}
      </button>
    {:else}
      <section class="option">
        <h2>{t('setup.unavailable.title', { method })}</h2>
        {#if auth?.detail}<p class="notice warn">{auth.detail}</p>{/if}
        <p class="muted">{t('setup.unavailable.text', { method })}</p>
      </section>
      {#if error}<p class="notice error" role="alert">{error}</p>{/if}
      <div class="stack">
        <button class="btn large" disabled={checking || step === 'working'} onclick={recheck}>
          <Icon name="refresh" size={18} />
          {t('setup.retry')}
        </button>
        <button class="btn primary large" disabled={step === 'working'} onclick={() => create(false)}>
          {step === 'working' ? t('setup.working') : t('setup.without')}
        </button>
      </div>
    {/if}
  {/if}
</SplitScreen>

<style>
  h1 {
    margin-bottom: 12px;
  }

  .lead {
    color: var(--ink-2);
    margin-bottom: 28px;
  }

  .option {
    padding: 18px 0;
    border-top: 1px solid var(--line);
    margin-bottom: 20px;
  }

  .option h2 {
    margin-bottom: 6px;
  }

  .option .notice {
    margin: 10px 0;
  }

  .wide {
    width: 100%;
  }

  .row {
    display: flex;
    gap: 8px;
    margin-top: 12px;
  }

  .stack {
    display: grid;
    gap: 10px;
  }

  .hint {
    margin-top: 14px;
    font-size: var(--text-s);
  }

  .confirm {
    margin: 22px 0 16px;
  }

  .notice {
    margin-bottom: 14px;
  }
</style>
