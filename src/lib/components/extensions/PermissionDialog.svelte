<!--
  Freigabe eines Plugins: zeigt, was es sehen darf, bevor es eingeschaltet wird.
-->
<script lang="ts">
  import { local } from '$lib/extensions.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import type { PluginInfo } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';

  let {
    open = $bindable(false),
    plugin,
    busy = false,
    onconfirm
  }: { open?: boolean; plugin: PluginInfo | null; busy?: boolean; onconfirm: (p: PluginInfo) => void } = $props();

  const ICONS: Record<string, string> = {
    storage: 'lock',
    accounts: 'wallet',
    categories: 'tag',
    transactions: 'swap',
    reports: 'chart',
    budgets: 'gauge'
  };
</script>

<Dialog bind:open title={plugin ? t('plugins.perm.title', { name: local(plugin.name) }) : ''}>
  {#if plugin}
    {#if plugin.changed}
      <p class="notice warn">{t('plugins.perm.changed')}</p>
    {/if}
    <p class="lead">{t('plugins.perm.lead')}</p>
    <ul class="perms">
      {#each plugin.permissions as p}
        <li>
          <span class="icon"><Icon name={ICONS[p] ?? 'info'} size={16} /></span>
          <span>
            <strong>{t(`plugins.perm.${p}`)}</strong>
            <small class="muted">{t(`plugins.perm.${p}.text`)}</small>
          </span>
        </li>
      {/each}
    </ul>
    <p class="never"><Icon name="shield" size={16} />{t('plugins.perm.never')}</p>
    {#if !plugin.builtin}
      <p class="muted small">{t('plugins.perm.thirdParty', { author: plugin.author ?? '–' })}</p>
    {/if}
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" disabled={busy || !plugin} onclick={() => plugin && onconfirm(plugin)}>{t('plugins.perm.allow')}</button>
  {/snippet}
</Dialog>

<style>
  .lead {
    margin: 0 0 12px;
  }

  .perms {
    list-style: none;
    margin: 0 0 14px;
    padding: 0;
    display: grid;
    gap: 10px;
  }

  .perms li {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }

  .perms strong {
    display: block;
    font-weight: 600;
  }

  .perms small {
    display: block;
    font-size: var(--text-xs);
  }

  .icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: var(--radius-s);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .never {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0 0 8px;
    padding: 10px 12px;
    border-radius: var(--radius-m);
    background: var(--surface-2);
    font-size: var(--text-s);
  }

  .never :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--ok);
  }

  .small {
    margin: 0;
    font-size: var(--text-xs);
  }

  .notice {
    margin-bottom: 12px;
  }
</style>
