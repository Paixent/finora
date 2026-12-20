<!-- Seite eines Plugins, z. B. /plugin?id=verleihen&page=main -->
<script lang="ts">
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
  import PluginView from '$lib/components/plugin/PluginView.svelte';
  import { errorText } from '$lib/app.svelte';
  import { extensions, loadPlugins, local } from '$lib/extensions.svelte';
  import { t } from '$lib/i18n/index.svelte';

  const id = $derived(page.url.searchParams.get('id') ?? '');
  const pageId = $derived(page.url.searchParams.get('page') ?? '');
  const plugin = $derived(extensions.plugins.find((p) => p.id === id));
  const view = $derived(plugin?.pages.find((p) => p.id === pageId) ?? plugin?.pages[0]);
  let title = $state<string | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    if (!extensions.pluginsLoaded) loadPlugins().catch((e) => (error = errorText(e)));
  });
</script>

{#if error}
  <p class="notice error" role="alert">{error}</p>
{:else if extensions.pluginsLoaded && (!plugin || !view)}
  <div class="missing">
    <h1>{t('plugins.page.missing')}</h1>
    <a class="btn" href="/erweiterungen?tab=plugins"><Icon name="puzzle" size={16} />{t('plugins.page.manage')}</a>
  </div>
{:else if plugin && view}
  <header class="head">
    <div>
      <p class="eyebrow"><Icon name="puzzle" size={14} />{t('plugins.page.eyebrow', { name: local(plugin.name) })}</p>
      <h1>{title ?? local(view.title)}</h1>
    </div>
    {#if plugin.pages.length > 1}
      <div class="segmented" role="tablist" aria-label={local(plugin.name)}>
        {#each plugin.pages as p}
          <a role="tab" aria-selected={p.id === view.id} class:active={p.id === view.id} href={`/plugin?id=${plugin.id}&page=${p.id}`}>{local(p.title)}</a>
        {/each}
      </div>
    {/if}
  </header>

  {#if !plugin.enabled}
    <div class="notice warn" role="alert">
      <p>{plugin.changed ? t('plugins.page.changed') : plugin.needsApproval ? t('plugins.page.approval') : t('plugins.page.disabled')}</p>
      <a class="btn small" href="/erweiterungen?tab=plugins">{t('plugins.page.manage')}</a>
    </div>
  {:else}
    {#key `${plugin.id}|${view.id}`}
      <PluginView {plugin} target={`page:${view.id}`} ontitle={(t) => (title = t)} />
    {/key}
  {/if}
{/if}

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 24px;
  }

  .eyebrow {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 4px;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-3);
  }

  .segmented {
    display: inline-flex;
    padding: 3px;
    border-radius: var(--radius-m);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }

  .segmented a {
    padding: 6px 12px;
    border-radius: var(--radius-s);
    color: var(--ink-2);
    text-decoration: none;
    font-weight: 560;
    font-size: var(--text-s);
  }

  .segmented a.active {
    background: var(--surface);
    color: var(--ink);
    box-shadow: 0 1px 2px rgb(0 0 0 / 8%);
  }

  .missing {
    display: grid;
    justify-items: start;
    gap: 16px;
  }

  .notice.warn {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
  }

  .notice p {
    margin: 0;
  }

  a.btn {
    text-decoration: none;
  }
</style>
