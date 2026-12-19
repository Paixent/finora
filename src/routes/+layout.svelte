<script lang="ts">
  import '@fontsource-variable/hanken-grotesk/wght.css';
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { app, boot } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import LockScreen from '$lib/components/LockScreen.svelte';
  import Setup from '$lib/components/Setup.svelte';
  import Shell from '$lib/components/Shell.svelte';
  import UpdateBanner from '$lib/components/UpdateBanner.svelte';

  let { children }: { children: Snippet } = $props();

  onMount(() => {
    boot();
  });
</script>

<svelte:head>
  <title>{t('app.name')}</title>
</svelte:head>

<UpdateBanner />

{#if app.booting}
  <div class="boot" aria-busy="true"></div>
{:else if app.fatal}
  <div class="fatal" role="alert">
    <h1>{t('app.name')}</h1>
    <p>{t('errors.generic', { message: app.fatal.message })}</p>
  </div>
{:else if app.status?.state === 'needs_setup'}
  <Setup />
{:else if app.status?.state === 'locked'}
  <LockScreen />
{:else}
  <Shell>
    {@render children()}
  </Shell>
{/if}

<style>
  .boot {
    height: 100vh;
    background: var(--bg);
  }

  .fatal {
    max-width: 520px;
    margin: 20vh auto 0;
    padding: 0 24px;
  }

  .fatal p {
    margin-top: 12px;
    color: var(--danger);
  }
</style>
