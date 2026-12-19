<!-- Schmale Leiste oben: zeigt an, wenn ein Update kommt, geladen oder installiert wird. -->
<script lang="ts">
  import { api } from '$lib/api';
  import { app } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  const u = $derived(app.update);
  const visible = $derived(
    !!u &&
      !app.updateDismissed &&
      (u.stage === 'downloading' ||
        u.stage === 'installing' ||
        u.stage === 'restarting' ||
        (u.stage === 'error' && u.phase === 'install') ||
        (u.stage === 'available' && !app.status?.config.autoUpdate))
  );
  const percent = $derived(
    u?.stage === 'downloading' && u.total ? Math.min(100, Math.round((u.downloaded / u.total) * 100)) : null
  );
  const text = $derived.by(() => {
    if (!u) return '';
    switch (u.stage) {
      case 'available':
        return t('update.available', { version: u.version });
      case 'downloading':
        return percent === null
          ? t('update.downloadingUnknown', { version: u.version })
          : t('update.downloading', { version: u.version, percent });
      case 'installing':
        return t('update.installing', { version: u.version });
      case 'restarting':
        return t('update.restarting');
      case 'error':
        return t('update.error');
      default:
        return '';
    }
  });
</script>

{#if visible && u}
  <div class="bar" class:error={u.stage === 'error'} role="status" aria-live="polite">
    <Icon name={u.stage === 'error' ? 'info' : 'download'} size={16} />
    <span class="text">{text}</span>
    {#if u.stage === 'available'}
      <button class="action" onclick={() => api.checkForUpdates(true)}>{t('update.install')}</button>
    {/if}
    {#if u.stage === 'available' || u.stage === 'error'}
      <button class="close" aria-label={t('update.dismiss')} onclick={() => (app.updateDismissed = true)}>
        <Icon name="x" size={16} />
      </button>
    {/if}
    {#if percent !== null}
      <span class="progress" style:width="{percent}%"></span>
    {/if}
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    z-index: 50;
    top: 12px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 360px;
    max-width: calc(100vw - 32px);
    padding: 10px 12px 10px 14px;
    overflow: hidden;
    border-radius: var(--radius-m);
    background: var(--ink);
    color: var(--bg);
    box-shadow: var(--shadow);
    font-size: var(--text-s);
    font-weight: 520;
  }

  .bar.error {
    background: var(--danger);
    color: #fff;
  }

  .text {
    flex: 1;
  }

  .action {
    height: 28px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-s);
    background: var(--accent);
    color: var(--accent-ink);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .close {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: inherit;
    cursor: pointer;
    opacity: 0.8;
  }

  .close:hover {
    opacity: 1;
  }

  .progress {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: var(--accent);
    transition: width 300ms var(--ease);
  }
</style>
