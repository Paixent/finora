<!--
  Themes wie Texture Packs: aktive Themes in einer sortierbaren Liste (oben gewinnt),
  darunter alle anderen. Teil-Themes ändern nur ihren Bereich (z. B. nur PDF).
-->
<script lang="ts">
  import { api, chooseFile, chooseSavePath } from '$lib/api';
  import { app, applyConfig, errorText, saveConfig } from '$lib/app.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { BASE_THEME, areasOf, setCatalog, swatches, textOf, themeById, themeState, type ThemeEntry } from '$lib/themes.svelte';
  import type { ThemePreview } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import InfoTip from '../InfoTip.svelte';
  import ThemeDialog from './ThemeDialog.svelte';

  const config = $derived(app.status?.config);
  const stack = $derived(config?.themes?.length ? config.themes : [BASE_THEME]);
  const active = $derived(stack.map((id) => themeById(id)).filter((x): x is ThemeEntry => !!x));
  const others = $derived(themeState.catalog.filter((th) => !stack.includes(th.id)));

  let error = $state<string | null>(null);
  let dialogOpen = $state(false);
  let imported = $state<ThemePreview | null>(null);
  let base = $state<string | null>(null);
  let removing = $state<ThemeEntry | null>(null);
  let removeOpen = $state(false);
  let notice = $state<string | null>(null);

  const name = (th: ThemeEntry) => textOf(th.name, i18n.locale);
  const description = (th: ThemeEntry) => textOf(th.description, i18n.locale);

  async function setStack(next: string[]) {
    if (!config) return;
    error = null;
    try {
      await saveConfig({ ...config, themes: next.length ? next : [BASE_THEME] });
    } catch (e) {
      error = errorText(e);
    }
  }

  function move(id: string, by: -1 | 1) {
    const next = [...stack];
    const i = next.indexOf(id);
    const j = i + by;
    if (i < 0 || j < 0 || j >= next.length) return;
    [next[i], next[j]] = [next[j], next[i]];
    setStack(next);
  }

  const activate = (id: string) => setStack([id, ...stack.filter((x) => x !== id)]);
  const deactivate = (id: string) => setStack(stack.filter((x) => x !== id));

  async function refresh() {
    setCatalog(await api.themes());
  }

  function create(from: string | null = null) {
    imported = null;
    base = from;
    dialogOpen = true;
  }

  async function importFile() {
    error = null;
    const path = await chooseFile(t('themes.file'), ['json']);
    if (!path) return;
    try {
      imported = await api.themeCheckFile(path);
      base = null;
      dialogOpen = true;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function installed(id: string, activateNow: boolean) {
    await refresh();
    notice = t('themes.installed', { name: name(themeById(id)!) });
    if (activateNow) await activate(id);
  }

  async function exportTheme(th: ThemeEntry) {
    error = null;
    const path = await chooseSavePath(`${th.id}.json`, t('themes.file'), ['json']);
    if (!path) return;
    try {
      await api.themeExport(th.id, path.toLowerCase().endsWith('.json') ? path : `${path}.json`);
      notice = t('themes.exported', { name: name(th) });
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove() {
    if (!removing) return;
    error = null;
    try {
      const next = await api.themeRemove(removing.id);
      if (app.status) app.status.config = next;
      await refresh();
      applyConfig(next);
      notice = t('themes.removed', { name: name(removing) });
    } catch (e) {
      error = errorText(e);
    } finally {
      removeOpen = false;
    }
  }
</script>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}
{#if notice}<p class="notice ok" role="status"><Icon name="check" size={16} />{notice}</p>{/if}

<section class="ext-section" aria-labelledby="active-themes">
  <div class="ext-section-head">
    <h2 id="active-themes">
      {t('themes.active.title')}
      <InfoTip topic={t('themes.active.title')} text={t('themes.active.info')} />
    </h2>
    <div class="ext-actions">
      <button class="btn" onclick={importFile}><Icon name="upload" size={16} />{t('themes.import')}</button>
      <button class="btn primary" onclick={() => create()}><Icon name="plus" size={16} />{t('themes.create')}</button>
    </div>
  </div>

  <ol class="stack">
    {#each active as th, i (th.id)}
      <li>
        <span class="rank" aria-hidden="true">{i + 1}</span>
        <span class="swatches small" aria-hidden="true">{#each swatches(th) as c}<span style:background={c}></span>{/each}</span>
        <span class="info">
          <strong>{name(th)}</strong>
          <span class="chips">
            {#each areasOf(th) as a}<span class="chip">{t(`themes.area.${a}`)}</span>{/each}
            {#if i === 0}<span class="chip accent">{t('themes.top')}</span>{/if}
          </span>
        </span>
        <span class="tools">
          <button class="ext-icon-btn" aria-label={t('themes.up', { name: name(th) })} disabled={i === 0} onclick={() => move(th.id, -1)}><Icon name="up" size={16} /></button>
          <button class="ext-icon-btn" aria-label={t('themes.down', { name: name(th) })} disabled={i === active.length - 1} onclick={() => move(th.id, 1)}><Icon name="down" size={16} /></button>
          <button class="btn small ghost" disabled={active.length === 1 && th.id === BASE_THEME} onclick={() => deactivate(th.id)}>{t('themes.deactivate')}</button>
        </span>
      </li>
    {/each}
    {#if !stack.includes(BASE_THEME)}
      <li class="base">
        <span class="rank" aria-hidden="true"><Icon name="layers" size={14} /></span>
        <span class="info">
          <strong>{name(themeById(BASE_THEME)!)}</strong>
          <span class="muted">{t('themes.base')}</span>
        </span>
      </li>
    {/if}
  </ol>
</section>

<section class="ext-section" aria-labelledby="more-themes">
  <div class="ext-section-head">
    <h2 id="more-themes">{t('themes.more.title')}</h2>
    <a class="btn small ghost" href="/erweiterungen?tab=marketplace"><Icon name="store" size={16} />{t('themes.more.market')}</a>
  </div>
  {#if others.length}
    <div class="ext-grid">
      {#each others as th (th.id)}
        <article class="ext-card">
          <div class="swatches" aria-hidden="true">{#each swatches(th) as c}<span style:background={c}></span>{/each}</div>
          <div>
            <h3>{name(th)}</h3>
            {#if description(th)}<p>{description(th)}</p>{/if}
          </div>
          <div class="chips">
            {#each areasOf(th) as a}<span class="chip">{t(`themes.area.${a}`)}</span>{/each}
            {#if !th.builtin}<span class="chip ok">{t('themes.installedChip')}</span>{/if}
          </div>
          <span class="ext-meta">{th.author ?? '–'} · v{th.version}</span>
          <div class="foot">
            <button class="btn small" onclick={() => activate(th.id)}>{t('themes.activate')}</button>
            <button class="ext-icon-btn" aria-label={t('themes.copyEdit', { name: name(th) })} title={t('themes.copyEdit', { name: name(th) })} onclick={() => create(th.id)}><Icon name="wand" size={16} /></button>
            <button class="ext-icon-btn" aria-label={t('themes.export', { name: name(th) })} title={t('themes.export', { name: name(th) })} onclick={() => exportTheme(th)}><Icon name="download" size={16} /></button>
            {#if !th.builtin}
              <button class="ext-icon-btn danger" aria-label={t('themes.remove', { name: name(th) })} title={t('themes.remove', { name: name(th) })} onclick={() => ((removing = th), (removeOpen = true))}><Icon name="trash" size={16} /></button>
            {/if}
          </div>
        </article>
      {/each}
    </div>
  {:else}
    <p class="ext-empty">{t('themes.more.empty')}</p>
  {/if}
</section>

<p class="ext-hint"><Icon name="info" size={16} />{t('themes.hint')}</p>

<ThemeDialog bind:open={dialogOpen} initial={imported} {base} oninstalled={installed} />

<Dialog bind:open={removeOpen} title={t('themes.remove.title')}>
  <p>{t('themes.remove.text', { name: removing ? name(removing) : '' })}</p>
  {#snippet footer()}
    <button class="btn" onclick={() => (removeOpen = false)}>{t('common.cancel')}</button>
    <button class="btn danger" onclick={remove}>{t('common.delete')}</button>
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

  .stack {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .stack li {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
  }

  .stack li + li {
    border-top: 1px solid var(--line);
  }

  .stack li.base {
    background: var(--surface-2);
    border-radius: 0 0 var(--radius-l) var(--radius-l);
  }

  .rank {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    flex: none;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--ink-2);
    font-size: var(--text-xs);
    font-weight: 650;
  }

  .info {
    display: grid;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .info .muted {
    font-size: var(--text-xs);
  }

  .tools {
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
