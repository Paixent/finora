<!--
  Modaler Dialog auf Basis von <dialog>: Escape und Klick neben das Fenster schließen ihn.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  let {
    open = $bindable(false),
    title,
    wide = false,
    children,
    footer,
    onclose
  }: {
    open?: boolean;
    title: string;
    wide?: boolean;
    children: Snippet;
    footer?: Snippet;
    onclose?: () => void;
  } = $props();

  let el: HTMLDialogElement;

  $effect(() => {
    if (!el) return;
    if (open && !el.open) el.showModal();
    else if (!open && el.open) el.close();
  });
</script>

<dialog
  bind:this={el}
  class:wide
  aria-label={title}
  onclose={() => {
    open = false;
    onclose?.();
  }}
  onclick={(e) => {
    if (e.target === el) open = false;
  }}
>
  {#if open}
    <div class="frame">
      <header>
        <h2>{title}</h2>
        <button class="close" type="button" aria-label={t('common.close')} onclick={() => (open = false)}>
          <Icon name="x" />
        </button>
      </header>
      <div class="body">{@render children()}</div>
      {#if footer}<footer>{@render footer()}</footer>{/if}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 48px));
    max-height: calc(100vh - 64px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
    color: var(--ink);
    box-shadow: var(--shadow);
  }

  dialog.wide {
    width: min(760px, calc(100vw - 48px));
  }

  dialog::backdrop {
    background: rgb(10 12 16 / 45%);
  }

  .frame {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 66px);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 18px 20px 12px 24px;
  }

  h2 {
    font-size: var(--text-l);
  }

  .close {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .close:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .body {
    padding: 4px 24px 20px;
    overflow-y: auto;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    padding: 14px 24px;
    border-top: 1px solid var(--line);
    background: var(--surface-2);
    border-radius: 0 0 var(--radius-l) var(--radius-l);
  }
</style>
