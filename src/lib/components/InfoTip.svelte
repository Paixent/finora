<!--
  ⓘ-Erklärung: Klick öffnet eine kurze Erklärung, Escape oder Klick daneben schließt sie.
-->
<script lang="ts">
  import { t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  let { text, topic }: { text: string; topic: string } = $props();
  let open = $state(false);
  let root: HTMLSpanElement;
  const id = `info-${Math.random().toString(36).slice(2, 9)}`;

  function onWindowClick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') open = false;
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onKey} />

<span class="info" bind:this={root}>
  <button
    type="button"
    class="trigger"
    aria-expanded={open}
    aria-controls={id}
    aria-label={t('info.label', { topic })}
    onclick={() => (open = !open)}
  >
    <Icon name="info" size={16} />
  </button>
  {#if open}
    <span class="pop" role="note" {id}>{text}</span>
  {/if}
</span>

<style>
  .info {
    position: relative;
    display: inline-flex;
    vertical-align: middle;
  }

  .trigger {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .trigger:hover,
  .trigger[aria-expanded='true'] {
    color: var(--accent);
    background: var(--accent-soft);
  }

  .pop {
    position: absolute;
    z-index: 30;
    top: calc(100% + 6px);
    left: -8px;
    width: min(340px, 70vw);
    padding: 12px 14px;
    border-radius: var(--radius-m);
    background: var(--surface);
    border: 1px solid var(--line);
    box-shadow: var(--shadow);
    color: var(--ink);
    font-size: var(--text-s);
    font-weight: 400;
    line-height: 1.55;
    text-align: left;
  }
</style>
