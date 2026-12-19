<!-- Hauptansicht nach dem Entsperren: Seitenleiste, Inhalt und automatische Sperre. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api } from '$lib/api';
  import { app, errorText, refreshStatus } from '$lib/app.svelte';
  import { ledger, loadLedger } from '$lib/ledger.svelte';
  import { loadAi } from '$lib/ai.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';
  import Mark from './Mark.svelte';

  let { children }: { children: Snippet } = $props();

  const nav: { href: string | null; icon: string; key: string; gap?: boolean }[] = [
    { href: '/', icon: 'home', key: 'nav.overview' },
    { href: '/umsaetze', icon: 'swap', key: 'nav.transactions' },
    { href: '/konten', icon: 'wallet', key: 'nav.accounts' },
    { href: '/kategorien', icon: 'tag', key: 'nav.categories' },
    { href: '/vertraege', icon: 'calendar', key: 'nav.contracts' },
    { href: '/budgets', icon: 'gauge', key: 'nav.budgets' },
    { href: '/prognose', icon: 'trend', key: 'nav.forecast' },
    { href: '/sparziele', icon: 'target', key: 'nav.goals' },
    { href: '/vermoegen', icon: 'layers', key: 'nav.wealth' },
    { href: '/berichte', icon: 'chart', key: 'nav.reports' },
    { href: '/import', icon: 'upload', key: 'nav.import' },
    { href: '/logbuch', icon: 'list', key: 'nav.logbook', gap: true },
    { href: '/einstellungen', icon: 'sliders', key: 'nav.settings' }
  ];

  function isActive(href: string) {
    const path = page.url.pathname.replace(/\/$/, '') || '/';
    return href === '/' ? path === '/' : path.startsWith(href);
  }

  async function lockNow(reason: 'manual' | 'auto') {
    await api.lock(reason);
    await refreshStatus();
  }

  let loadError = $state<string | null>(null);

  // Automatische Sperre nach Inaktivität.
  let lastActivity = Date.now();
  onMount(() => {
    loadLedger().catch((e) => (loadError = errorText(e)));
    loadAi();
    const touch = () => (lastActivity = Date.now());
    const events = ['pointerdown', 'pointermove', 'keydown', 'wheel'] as const;
    events.forEach((e) => window.addEventListener(e, touch, { passive: true }));
    const timer = setInterval(() => {
      const minutes = app.status?.config.autoLockMinutes ?? 0;
      const busy = app.update?.stage === 'downloading' || app.update?.stage === 'installing';
      if (minutes > 0 && !busy && Date.now() - lastActivity > minutes * 60_000) {
        lockNow('auto');
      }
    }, 15_000);
    return () => {
      clearInterval(timer);
      events.forEach((e) => window.removeEventListener(e, touch));
    };
  });
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Finora">
    <a class="brand" href="/">
      <Mark size={30} />
      <span>
        <strong>{t('app.name')}</strong>
        <small>{t('app.subtitle')}</small>
      </span>
    </a>

    <ul>
      {#each nav as item}
        <li class:gap={item.gap}>
          {#if item.href}
            <a href={item.href} class:active={isActive(item.href)} aria-current={isActive(item.href) ? 'page' : undefined}>
              <Icon name={item.icon} />
              {t(item.key)}
            </a>
          {:else}
            <span class="disabled" aria-disabled="true">
              <Icon name={item.icon} />
              {t(item.key)}
              <em>{t('nav.soon')}</em>
            </span>
          {/if}
        </li>
      {/each}
    </ul>

    <div class="foot">
      <button class="btn ghost lock" onclick={() => lockNow('manual')}>
        <Icon name="lock" />
        {t('nav.lock')}
      </button>
      <span class="version">{app.status?.version}</span>
    </div>
  </nav>

  <main class="content">
    <div class="inner">
      {#if loadError}
        <p class="notice error" role="alert">{loadError}</p>
      {:else if ledger.loaded}
        {@render children()}
      {/if}
    </div>
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--sidebar) 1fr;
    height: 100vh;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    padding: 20px 14px 16px;
    border-right: 1px solid var(--line);
    background: var(--surface);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px 22px;
    color: var(--ink);
    text-decoration: none;
  }

  .brand strong {
    display: block;
    font-size: var(--text-l);
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.1;
  }

  .brand small {
    display: block;
    font-size: var(--text-xs);
    color: var(--ink-3);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }

  li.gap {
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }

  li a,
  li .disabled {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 38px;
    padding: 0 10px;
    border-radius: var(--radius-s);
    color: var(--ink-2);
    text-decoration: none;
    font-weight: 540;
  }

  li a:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  li a.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .disabled {
    opacity: 0.55;
    cursor: default;
  }

  .disabled em {
    margin-left: auto;
    font-style: normal;
    font-size: var(--text-xs);
    color: var(--ink-3);
  }

  .foot {
    margin-top: auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }

  .lock {
    padding: 0 10px;
  }

  .version {
    font-size: var(--text-xs);
    color: var(--ink-3);
    padding-right: 8px;
  }

  .content {
    overflow-y: auto;
  }

  .inner {
    max-width: var(--content);
    padding: 40px 48px 64px;
  }

  @media (min-width: 1500px) {
    .inner {
      max-width: calc(var(--content) + 160px);
    }
  }
</style>
