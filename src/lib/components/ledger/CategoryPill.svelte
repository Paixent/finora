<!-- Kategorie mit Farbpunkt; ohne Kategorie gestrichelt. Von der KI zugeordnet: Zauberstab. -->
<script lang="ts">
  import { t } from '$lib/i18n/index.svelte';
  import { categoryColor, categoryName, categoryPath } from '$lib/ledger.svelte';
  import Icon from '../Icon.svelte';

  let { id, path = false, ai = false }: { id: string | null; path?: boolean; ai?: boolean } = $props();
</script>

<span class="pill" class:none={!id} title={id ? categoryPath(id) : undefined}>
  <span class="dot" style:background={id ? categoryColor(id) : 'transparent'}></span>
  <span class="name">{path ? categoryPath(id) : categoryName(id)}</span>
  {#if ai && id}<span class="ai" title={t('tx.categoryByAi.short')}><Icon name="wand" size={13} /></span>{/if}
</span>

<style>
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    max-width: 100%;
    font-size: var(--text-s);
    color: var(--ink-2);
  }

  .dot {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }

  .none .dot {
    border: 1.5px dashed var(--ink-3);
  }

  .none {
    color: var(--ink-3);
    font-style: italic;
  }

  .ai {
    display: inline-flex;
    flex: none;
    color: var(--ink-3);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
