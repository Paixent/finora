<!-- Erweiterungen: Themes, Sprachen, Plugins und Marketplace an einem Ort. -->
<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ThemesTab from '$lib/components/extensions/ThemesTab.svelte';
  import LanguagesTab from '$lib/components/extensions/LanguagesTab.svelte';
  import PluginsTab from '$lib/components/extensions/PluginsTab.svelte';
  import MarketplaceTab from '$lib/components/extensions/MarketplaceTab.svelte';
  import '$lib/components/extensions/extensions.css';

  const tabs = [
    { id: 'themes', icon: 'palette' },
    { id: 'languages', icon: 'globe' },
    { id: 'plugins', icon: 'puzzle' },
    { id: 'marketplace', icon: 'store' }
  ] as const;
  type Tab = (typeof tabs)[number]['id'];

  const tab = $derived<Tab>((tabs.find((x) => x.id === page.url.searchParams.get('tab'))?.id ?? 'themes') as Tab);

  function show(id: Tab) {
    goto(`/erweiterungen?tab=${id}`, { replaceState: true, noScroll: true, keepFocus: true });
  }
</script>

<header class="head">
  <div>
    <h1>{t('ext.title')}</h1>
    <p class="muted">{t(`ext.lead.${tab}`)}</p>
  </div>
</header>

<div class="tabs" role="tablist" aria-label={t('ext.title')}>
  {#each tabs as x}
    <button role="tab" aria-selected={tab === x.id} class:active={tab === x.id} onclick={() => show(x.id)}>
      <Icon name={x.icon} size={16} />{t(`ext.tab.${x.id}`)}
    </button>
  {/each}
</div>

{#if tab === 'themes'}
  <ThemesTab />
{:else if tab === 'languages'}
  <LanguagesTab />
{:else if tab === 'plugins'}
  <PluginsTab />
{:else}
  <MarketplaceTab />
{/if}

<style>
  .head {
    margin-bottom: 20px;
  }

  .head p {
    margin-top: 6px;
    max-width: 64ch;
  }

  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 24px;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-bottom: -1px;
    padding: 10px 14px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--ink-2);
    font: inherit;
    font-weight: 560;
    cursor: pointer;
  }

  .tabs button:hover {
    color: var(--ink);
  }

  .tabs button.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }
</style>
