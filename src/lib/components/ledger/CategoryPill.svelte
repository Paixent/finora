<!-- Kategorie mit Farbpunkt; ohne Kategorie gestrichelt. -->
<script lang="ts">
  import { categoryColor, categoryName, categoryPath } from '$lib/ledger.svelte';

  let { id, path = false }: { id: string | null; path?: boolean } = $props();
</script>

<span class="pill" class:none={!id} title={id ? categoryPath(id) : undefined}>
  <span class="dot" style:background={id ? categoryColor(id) : 'transparent'}></span>
  <span class="name">{path ? categoryPath(id) : categoryName(id)}</span>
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

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
