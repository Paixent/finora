<!--
  Plugins: ein- und ausschalten (mit Freigabe der Rechte), installieren, entfernen,
  eigene Daten exportieren oder löschen.
-->
<script lang="ts">
  import { onMount } from 'svelte';
  import { api, chooseFile, chooseSavePath, inTauri } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { extensions, loadPlugins, local, pluginHref, updatePlugin } from '$lib/extensions.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import type { PluginInfo } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import PermissionDialog from './PermissionDialog.svelte';

  const DOCS = 'https://github.com/Paixent/finora/blob/main/docs/PLUGINS.md';

  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let permOpen = $state(false);
  let permFor = $state<PluginInfo | null>(null);
  let removeOpen = $state(false);
  let removing = $state<PluginInfo | null>(null);
  let deleteData = $state(true);
  let clearOpen = $state(false);
  let clearing = $state<PluginInfo | null>(null);

  onMount(() => {
    loadPlugins().catch((e) => (error = errorText(e)));
  });

  function bytes(n: number) {
    if (n < 1024) return `${n} B`;
    const f = new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 1 });
    return n < 1024 * 1024 ? `${f.format(n / 1024)} KB` : `${f.format(n / 1024 / 1024)} MB`;
  }

  function askEnable(p: PluginInfo) {
    permFor = p;
    permOpen = true;
  }

  async function enable(p: PluginInfo) {
    busy = p.id;
    error = null;
    try {
      updatePlugin(await api.pluginEnable(p.id, p.permissions));
      notice = t('plugins.enabled', { name: local(p.name) });
      permOpen = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function disable(p: PluginInfo) {
    busy = p.id;
    error = null;
    try {
      updatePlugin(await api.pluginDisable(p.id));
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function installFile() {
    error = null;
    const path = await chooseFile(t('plugins.file'), ['wasm']);
    if (!path) return;
    try {
      const r = await api.pluginInstallFile(path);
      await loadPlugins();
      notice = r.previous
        ? t('plugins.updated', { name: local(r.plugin.name), version: r.plugin.version })
        : t('plugins.installed', { name: local(r.plugin.name) });
      if (!r.plugin.enabled) askEnable(r.plugin);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function exportData(p: PluginInfo) {
    error = null;
    const path = await chooseSavePath(`${p.id}-daten.json`, t('plugins.dataFile'), ['json']);
    if (!path) return;
    try {
      const n = await api.pluginExportData(p.id, path.toLowerCase().endsWith('.json') ? path : `${path}.json`);
      notice = t('plugins.dataExported', { count: n });
    } catch (e) {
      error = errorText(e);
    }
  }

  async function clearData() {
    if (!clearing) return;
    try {
      updatePlugin(await api.pluginClearData(clearing.id));
      notice = t('plugins.dataCleared', { name: local(clearing.name) });
    } catch (e) {
      error = errorText(e);
    } finally {
      clearOpen = false;
    }
  }

  async function remove() {
    if (!removing) return;
    try {
      await api.pluginRemove(removing.id, deleteData);
      await loadPlugins();
      notice = t('plugins.removed', { name: local(removing.name) });
    } catch (e) {
      error = errorText(e);
    } finally {
      removeOpen = false;
    }
  }

  /** Öffnet einen GitHub-Link im Browser (mehr erlaubt die App nicht). */
  async function openLink(e: MouseEvent, url: string) {
    e.preventDefault();
    if (inTauri) {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } else window.open(url, '_blank', 'noopener');
  }

  const onGithub = (url: string) => url.startsWith('https://github.com/');
</script>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}<p class="notice ok" role="status"><Icon name="check" size={16} />{notice}</p>{/if}

<p class="ext-hint"><Icon name="shield" size={16} />{t('plugins.sandbox')}</p>

<section class="ext-section" aria-labelledby="plugins-title">
  <div class="ext-section-head">
    <h2 id="plugins-title">{t('plugins.title')}</h2>
    <div class="ext-actions">
      <a class="btn ghost" href={DOCS} onclick={(e) => openLink(e, DOCS)}><Icon name="file" size={16} />{t('plugins.develop')}</a>
      <button class="btn" onclick={installFile}><Icon name="upload" size={16} />{t('plugins.install')}</button>
    </div>
  </div>

  {#if extensions.pluginsLoaded && !extensions.plugins.length}
    <p class="ext-empty">{t('plugins.empty')}</p>
  {/if}

  <ul class="plugins">
    {#each extensions.plugins as p (p.id)}
      <li class="ext-card" class:off={!p.enabled}>
        <div class="top">
          <span class="picon"><Icon name={p.pages[0]?.icon ?? 'puzzle'} size={20} /></span>
          <div class="title">
            <h3>{local(p.name)}</h3>
            <span class="ext-meta">
              v{p.version} · {p.builtin ? t('plugins.builtin') : t('plugins.byAuthor', { author: p.author ?? '–' })}
              {#if p.dataSize > 0} · {t('plugins.data', { size: bytes(p.dataSize) })}{/if}
            </span>
          </div>
          <label class="toggle">
            <span class="visually-hidden">{t('plugins.toggle', { name: local(p.name) })}</span>
            <input
              type="checkbox"
              class="switch"
              checked={p.enabled}
              disabled={busy === p.id}
              onclick={(e) => {
                e.preventDefault();
                if (p.enabled) disable(p);
                else askEnable(p);
              }}
            />
          </label>
        </div>
        {#if p.description}<p>{local(p.description)}</p>{/if}
        {#if p.changed || p.needsApproval}
          <p class="notice warn">
            {p.changed ? t('plugins.changedNotice') : t('plugins.approvalNotice')}
            <button class="link-btn" onclick={() => askEnable(p)}>{t('plugins.review')}</button>
          </p>
        {/if}
        <div class="chips">
          {#each p.permissions.filter((x) => x !== 'storage') as perm}
            <span class="chip" class:accent={p.granted.includes(perm)}>{t(`plugins.perm.${perm}`)}</span>
          {:else}
            <span class="chip ok">{t('plugins.noAccess')}</span>
          {/each}
          {#each p.widgets as w}<span class="chip">{t('plugins.widget', { name: local(w.title) })}</span>{/each}
        </div>
        <div class="foot">
          {#if p.enabled && p.pages.length}
            <a class="btn small primary" href={pluginHref(p.id, p.pages[0].id)}>{t('plugins.open')}</a>
          {/if}
          <button class="btn small ghost" disabled={p.dataSize === 0} onclick={() => exportData(p)}><Icon name="download" size={14} />{t('plugins.exportData')}</button>
          <button class="btn small ghost" disabled={p.dataSize === 0} onclick={() => ((clearing = p), (clearOpen = true))}>{t('plugins.clearData')}</button>
          {#if !p.builtin}
            <button class="btn small ghost danger-text" onclick={() => ((removing = p), (deleteData = true), (removeOpen = true))}><Icon name="trash" size={14} />{t('plugins.remove')}</button>
          {/if}
          {#if p.homepage && onGithub(p.homepage)}
            <a class="ext-meta home" href={p.homepage} title={p.homepage} onclick={(e) => openLink(e, p.homepage!)}>{t('settings.about.source')}</a>
          {:else if p.homepage}
            <span class="ext-meta home" title={p.homepage}>{p.homepage}</span>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
</section>

<PermissionDialog bind:open={permOpen} plugin={permFor} busy={busy !== null} onconfirm={enable} />

<Dialog bind:open={removeOpen} title={t('plugins.remove.title')}>
  <p>{t('plugins.remove.text', { name: removing ? local(removing.name) : '' })}</p>
  {#if removing && removing.dataSize > 0}
    <label class="check">
      <input type="checkbox" bind:checked={deleteData} />
      <span>{t('plugins.remove.data', { size: bytes(removing.dataSize) })}</span>
    </label>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={() => (removeOpen = false)}>{t('common.cancel')}</button>
    <button class="btn danger" onclick={remove}>{t('plugins.remove')}</button>
  {/snippet}
</Dialog>

<Dialog bind:open={clearOpen} title={t('plugins.clear.title')}>
  <p>{t('plugins.clear.text', { name: clearing ? local(clearing.name) : '' })}</p>
  {#snippet footer()}
    <button class="btn" onclick={() => (clearOpen = false)}>{t('common.cancel')}</button>
    <button class="btn danger" onclick={clearData}>{t('plugins.clearData')}</button>
  {/snippet}
</Dialog>

<style>
  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 16px;
  }

  .notice.ok {
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    border-color: transparent;
    color: var(--ink);
  }

  .notice.ok :global(svg) {
    color: var(--ok);
  }

  .plugins {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 12px;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .picon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: var(--radius-m);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .off .picon {
    background: var(--surface-2);
    color: var(--ink-3);
  }

  .title {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .toggle {
    display: flex;
    align-items: center;
  }

  .ext-card .notice.warn {
    margin: 0;
    color: var(--ink);
  }

  .danger-text:hover:not(:disabled) {
    color: var(--danger);
  }

  .home {
    margin-left: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 40%;
  }
</style>
