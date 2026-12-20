<!--
  Marketplace: Themes, Sprachen und Plugins aus GitHub-Repositories, mit einem Klick
  installiert. Geladen wird erst auf Knopfdruck (Verbindung zu GitHub).
-->
<script lang="ts">
  import { api } from '$lib/api';
  import { app, errorText, saveConfig } from '$lib/app.svelte';
  import { loadPlugins, local, updatePlugin } from '$lib/extensions.svelte';
  import { i18n, registerLocales, t } from '$lib/i18n/index.svelte';
  import { BASE_THEME, setCatalog } from '$lib/themes.svelte';
  import type { MarketItem, MarketKind, MarketSource, PluginInfo } from '$lib/types';
  import Icon from '../Icon.svelte';
  import InfoTip from '../InfoTip.svelte';
  import PermissionDialog from './PermissionDialog.svelte';

  const config = $derived(app.status?.config);

  let sources = $state<MarketSource[] | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let filter = $state<MarketKind | 'all'>('all');
  let search = $state('');
  let busy = $state<string | null>(null);
  let done = $state<Record<string, { kind: MarketKind; id: string; plugin: PluginInfo | null }>>({});
  let newSource = $state('');
  let sourceError = $state<string | null>(null);
  let permOpen = $state(false);
  let permFor = $state<PluginInfo | null>(null);

  const key = (i: MarketItem) => `${i.source}|${i.kind}|${i.id}`;
  const KINDS: MarketKind[] = ['theme', 'language', 'plugin'];
  const KIND_ICON: Record<MarketKind, string> = { theme: 'palette', language: 'globe', plugin: 'puzzle' };

  const items = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return (sources ?? [])
      .flatMap((s) => s.items.map((i) => ({ ...i, official: s.official })))
      .filter((i) => filter === 'all' || i.kind === filter)
      .filter(
        (i) =>
          !q ||
          [local(i.name), local(i.description), i.author ?? '', i.id].some((x) => x.toLowerCase().includes(q))
      );
  });

  const counts = $derived(
    Object.fromEntries(KINDS.map((k) => [k, (sources ?? []).reduce((n, s) => n + s.items.filter((i) => i.kind === k).length, 0)]))
  );

  async function load() {
    loading = true;
    error = null;
    try {
      sources = await api.marketplace();
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  async function install(item: MarketItem) {
    busy = key(item);
    error = null;
    try {
      const r = await api.marketplaceInstall(item.source, item.kind, item.id);
      done[key(item)] = { kind: r.kind, id: r.id, plugin: r.plugin };
      if (r.kind === 'theme') setCatalog(await api.themes());
      if (r.kind === 'language') registerLocales(await api.locales());
      if (r.kind === 'plugin') {
        await loadPlugins();
        if (r.plugin && !r.plugin.enabled) {
          permFor = r.plugin;
          permOpen = true;
        }
      }
      // Liste neu laden, damit „installiert“ und Updates stimmen.
      sources = await api.marketplace();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function activateTheme(id: string) {
    if (!config) return;
    const stack = config.themes?.length ? config.themes : [BASE_THEME];
    await saveConfig({ ...config, themes: [id, ...stack.filter((x) => x !== id)] }).catch((e) => (error = errorText(e)));
  }

  async function useLanguage(code: string) {
    if (!config) return;
    await saveConfig({ ...config, language: code }).catch((e) => (error = errorText(e)));
  }

  async function enablePlugin(p: PluginInfo) {
    try {
      updatePlugin(await api.pluginEnable(p.id, p.permissions));
      permOpen = false;
    } catch (e) {
      error = errorText(e);
    }
  }

  const REPO = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})\/[A-Za-z0-9._-]{1,100}$/;

  function normalize(input: string): string | null {
    let s = input.trim().replace(/\.git$/, '').replace(/\/+$/, '');
    s = s.replace(/^https?:\/\/(www\.)?github\.com\//i, '');
    return REPO.test(s) ? s : null;
  }

  async function addSource() {
    if (!config) return;
    const repo = normalize(newSource);
    if (!repo) {
      sourceError = t('market.sources.invalid');
      return;
    }
    sourceError = null;
    try {
      await saveConfig({ ...config, marketplaceSources: [...(config.marketplaceSources ?? []), repo] });
      newSource = '';
      if (sources) await load();
    } catch (e) {
      sourceError = errorText(e);
    }
  }

  async function removeSource(repo: string) {
    if (!config) return;
    await saveConfig({ ...config, marketplaceSources: (config.marketplaceSources ?? []).filter((s) => s !== repo) }).catch(
      (e) => (error = errorText(e))
    );
    if (sources) sources = sources.filter((s) => s.repo !== repo);
  }

  function size(n: number | null) {
    if (!n) return '';
    const f = new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 1 });
    return n < 1024 * 1024 ? `${f.format(n / 1024)} KB` : `${f.format(n / 1024 / 1024)} MB`;
  }
</script>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if !sources}
  <section class="intro">
    <span class="big-icon"><Icon name="store" size={28} /></span>
    <h2>{t('market.intro.title')}</h2>
    <p class="muted">{t('market.intro.text')}</p>
    <div class="row">
      <button class="btn primary" disabled={loading} onclick={load}>
        <Icon name="refresh" size={16} />{loading ? t('market.loading') : t('market.load')}
      </button>
      <InfoTip topic={t('market.privacy.title')} text={t('market.privacy')} />
    </div>
  </section>
{:else}
  <div class="bar">
    <div class="filters" role="radiogroup" aria-label={t('market.filter')}>
      <button role="radio" aria-checked={filter === 'all'} class="chip" class:accent={filter === 'all'} onclick={() => (filter = 'all')}>{t('market.filter.all')}</button>
      {#each KINDS.filter((k) => counts[k] > 0 || filter === k) as k}
        <button role="radio" aria-checked={filter === k} class="chip" class:accent={filter === k} onclick={() => (filter = k)}>
          <Icon name={KIND_ICON[k]} size={13} />{t(`market.kind.${k}`)} · {counts[k]}
        </button>
      {/each}
    </div>
    <input type="search" placeholder={t('market.search')} aria-label={t('market.search')} bind:value={search} />
    <button class="ext-icon-btn" aria-label={t('market.reload')} title={t('market.reload')} disabled={loading} onclick={load}><Icon name="refresh" size={16} /></button>
  </div>

  {#each sources.filter((s) => s.error) as s}
    <p class="notice warn">{t('market.sourceError', { repo: s.repo, reason: t(`errors.extension.${s.error}`) })}</p>
  {/each}

  {#if items.length}
    <div class="ext-grid">
      {#each items as item (key(item))}
        {@const state = done[key(item)]}
        <article class="ext-card">
          {#if item.kind === 'theme' && item.colors.length}
            <div class="swatches" aria-hidden="true">{#each item.colors.slice(0, 5) as c}<span style:background={c}></span>{/each}</div>
          {/if}
          <div class="title">
            <span class="kind"><Icon name={KIND_ICON[item.kind]} size={14} />{t(`market.kind.${item.kind}.one`)}</span>
            <h3>{local(item.name)}</h3>
            {#if item.description}<p>{local(item.description)}</p>{/if}
          </div>
          <div class="chips">
            {#if item.official}
              <span class="chip ok"><Icon name="check" size={12} />{t('market.official')}</span>
            {:else}
              <span class="chip warn" title={t('market.community.info')}>{t('market.community', { repo: item.source })}</span>
            {/if}
            {#each item.permissions.filter((p) => p !== 'storage') as p}<span class="chip">{t(`plugins.perm.${p}`)}</span>{/each}
          </div>
          <span class="ext-meta">
            {item.author ?? '–'} · v{item.version}{#if item.size}{' · '}{size(item.size)}{/if}
          </span>
          <div class="foot">
            {#if state}
              <span class="chip ok"><Icon name="check" size={12} />{t('market.done')}</span>
              {#if state.kind === 'theme'}
                <button class="btn small" onclick={() => activateTheme(state.id)}>{t('themes.activate')}</button>
              {:else if state.kind === 'language' && config?.language !== state.id}
                <button class="btn small" onclick={() => useLanguage(state.id)}>{t('langs.use')}</button>
              {/if}
            {:else if !item.compatible}
              <span class="chip warn">{t('market.needsApp', { version: item.minAppVersion ?? '?' })}</span>
            {:else if item.update}
              <button class="btn small primary" disabled={busy !== null} onclick={() => install(item)}>
                {busy === key(item) ? t('market.installing') : t('market.update', { version: item.version })}
              </button>
              <span class="ext-meta">{t('market.installedVersion', { version: item.installed ?? '' })}</span>
            {:else if item.installed}
              <span class="chip">{t('market.installed')}</span>
            {:else}
              <button class="btn small primary" disabled={busy !== null} onclick={() => install(item)}>
                {busy === key(item) ? t('market.installing') : t('market.install')}
              </button>
            {/if}
          </div>
        </article>
      {/each}
    </div>
  {:else}
    <p class="ext-empty">{t('market.empty')}</p>
  {/if}
{/if}

<section class="ext-section sources" aria-labelledby="sources-title">
  <div class="ext-section-head">
    <h2 id="sources-title">
      {t('market.sources.title')}
      <InfoTip topic={t('market.sources.title')} text={t('market.sources.info')} />
    </h2>
  </div>
  <ul class="source-list">
    <li>
      <Icon name="shield" size={16} />
      <span><strong>Paixent/finora</strong> <span class="muted">· {t('market.sources.official')}</span></span>
    </li>
    {#each config?.marketplaceSources ?? [] as repo}
      <li>
        <Icon name="link" size={16} />
        <span><strong>{repo}</strong> <span class="muted">· {t('market.sources.community')}</span></span>
        <button class="ext-icon-btn danger" aria-label={t('market.sources.remove', { repo })} onclick={() => removeSource(repo)}><Icon name="trash" size={16} /></button>
      </li>
    {/each}
  </ul>
  <form
    class="add"
    onsubmit={(e) => {
      e.preventDefault();
      addSource();
    }}
  >
    <input type="text" placeholder="owner/repository" aria-label={t('market.sources.add')} bind:value={newSource} />
    <button class="btn" type="submit" disabled={!newSource.trim()}><Icon name="plus" size={16} />{t('market.sources.add')}</button>
  </form>
  {#if sourceError}<p class="err">{sourceError}</p>{/if}
  <p class="muted small">{t('market.sources.hint')}</p>
</section>

<PermissionDialog bind:open={permOpen} plugin={permFor} onconfirm={enablePlugin} />

<style>
  .notice {
    margin-bottom: 14px;
  }

  .intro {
    display: grid;
    justify-items: center;
    gap: 8px;
    margin-bottom: 32px;
    padding: 40px 24px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
    text-align: center;
  }

  .intro p {
    max-width: 56ch;
    margin: 0 0 8px;
  }

  .big-icon {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    flex: 1;
  }

  .filters .chip {
    height: 28px;
    padding: 0 12px;
    border-radius: 14px;
    cursor: pointer;
    font: inherit;
    font-size: var(--text-s);
  }

  .bar input {
    width: 220px;
  }

  .title {
    display: grid;
    gap: 4px;
  }

  .kind {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-3);
  }

  .sources {
    margin-top: 36px;
  }

  .source-list {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .source-list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    color: var(--ink-2);
  }

  .source-list li span {
    flex: 1;
    color: var(--ink);
  }

  .source-list li + li {
    border-top: 1px solid var(--line);
  }

  .add {
    display: flex;
    gap: 8px;
  }

  .add input {
    flex: 1;
    max-width: 360px;
  }

  .err {
    margin: 6px 0 0;
    font-size: var(--text-s);
    color: var(--danger);
  }

  .small {
    margin: 8px 0 0;
    font-size: var(--text-xs);
  }
</style>
