<!--
  Zeigt eine Seite oder ein Widget eines Plugins: ruft das Plugin auf, zeichnet seine
  Bausteine und schickt Aktionen (Schaltflächen, Formulare) zurück. Der Zustand des
  Plugins bleibt erhalten, solange die App läuft.
-->
<script lang="ts">
  import { goto } from '$app/navigation';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import { errorText } from '$lib/app.svelte';
  import { callPlugin, local, pluginHref } from '$lib/extensions.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { untrack } from 'svelte';
  import type { PluginInfo, PluginReply } from '$lib/types';
  import PluginNode from './PluginNode.svelte';
  import { rec, setPluginContext } from './context';

  let {
    plugin,
    target,
    compact = false,
    ontitle
  }: { plugin: PluginInfo; target: string; compact?: boolean; ontitle?: (title: string | null) => void } = $props();

  let reply = $state<PluginReply | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let toast = $state<{ text: string; tone: string } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let confirmText = $state<string | null>(null);
  let confirmResolve: ((ok: boolean) => void) | null = null;
  let confirmOpen = $state(false);

  const key = $derived(`${plugin.id}|${target}`);

  function remember(state: unknown) {
    states.set(key, state ?? null);
  }

  function apply(r: PluginReply) {
    remember(r.state);
    if (r.toast && typeof r.toast.text === 'string') {
      toast = { text: r.toast.text.slice(0, 300), tone: r.toast.tone ?? 'ok' };
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => (toast = null), 4500);
    }
    if (typeof r.navigate === 'string' && r.navigate.startsWith('page:') && r.navigate !== target) {
      navigate(r.navigate);
      return;
    }
    reply = r;
    ontitle?.(typeof r.title === 'string' ? r.title : null);
  }

  async function render() {
    busy = true;
    try {
      apply(await callPlugin(plugin, { kind: 'render', target, state: states.get(key) ?? null }));
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function act(action: string, payload: unknown = null, values: Record<string, unknown> = {}) {
    if (busy) return;
    busy = true;
    try {
      apply(await callPlugin(plugin, { kind: 'action', target, action, payload, values, state: states.get(key) ?? null }));
      error = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function navigate(next: string) {
    const page = next.startsWith('page:') ? next.slice(5) : null;
    if (page && plugin.pages.some((p) => p.id === page)) goto(pluginHref(plugin.id, page));
  }

  function confirm(text: string): Promise<boolean> {
    confirmText = text.slice(0, 400);
    confirmOpen = true;
    return new Promise((resolve) => (confirmResolve = resolve));
  }

  function answer(ok: boolean) {
    confirmResolve?.(ok);
    confirmResolve = null;
    confirmOpen = false;
  }

  setPluginContext({
    act,
    navigate,
    confirm,
    busy: () => busy,
    get compact() {
      return compact;
    }
  });

  // Neu zeichnen, wenn Seite oder Sprache wechseln.
  $effect(() => {
    void key;
    void i18n.locale;
    untrack(() => {
      reply = null;
      render();
    });
  });
</script>

<script module lang="ts">
  /** Zustand je Plugin und Seite, solange die App läuft. */
  const states = new Map<string, unknown>();
</script>

<div class="pview" class:compact class:busy aria-busy={busy}>
  {#if error}
    <div class="perror" role="alert">
      <p><Icon name="alert" size={16} />{error}</p>
      <button class="btn small" onclick={render}><Icon name="refresh" size={14} />{t('plugins.retry')}</button>
    </div>
  {/if}
  {#if reply}
    {#each (reply.ui ?? []).slice(0, 100) as node}
      <PluginNode node={rec(node)} />
    {/each}
  {:else if !error}
    <div class="loading" aria-hidden="true"></div>
  {/if}
</div>

{#if toast}
  <div class="ptoast {toast.tone}" role="status">
    <Icon name={toast.tone === 'danger' ? 'alert' : toast.tone === 'warn' ? 'info' : 'check'} size={16} />
    <span>{toast.text}</span>
    <span class="from">{local(plugin.name)}</span>
  </div>
{/if}

<Dialog bind:open={confirmOpen} title={local(plugin.name)} onclose={() => answer(false)}>
  <p>{confirmText}</p>
  {#snippet footer()}
    <button class="btn" onclick={() => answer(false)}>{t('common.cancel')}</button>
    <button class="btn danger" onclick={() => answer(true)}>{t('plugins.confirm')}</button>
  {/snippet}
</Dialog>

<style>
  .pview {
    display: grid;
    gap: 16px;
    min-width: 0;
    transition: opacity 0.15s;
  }

  .pview.compact {
    gap: 12px;
  }

  .pview.busy {
    opacity: 0.75;
  }

  .loading {
    height: 120px;
    border-radius: var(--radius-l);
    background: linear-gradient(90deg, var(--surface-2), var(--surface), var(--surface-2));
    background-size: 200% 100%;
    animation: shimmer 1.2s linear infinite;
  }

  .compact .loading {
    height: 56px;
  }

  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }

  .perror {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--radius-m);
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--text-s);
  }

  .perror p {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin: 0;
  }

  .ptoast {
    position: fixed;
    left: 50%;
    bottom: 24px;
    z-index: 50;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: min(560px, calc(100vw - 48px));
    padding: 12px 16px;
    border-radius: var(--radius-m);
    background: var(--ink);
    color: var(--bg);
    box-shadow: var(--shadow);
    font-size: var(--text-s);
  }

  .ptoast.ok :global(svg) {
    color: color-mix(in srgb, var(--ok) 60%, var(--bg));
  }

  .ptoast.danger :global(svg) {
    color: color-mix(in srgb, var(--danger) 60%, var(--bg));
  }

  .ptoast .from {
    margin-left: 6px;
    opacity: 0.6;
    font-size: var(--text-xs);
    white-space: nowrap;
  }
</style>
