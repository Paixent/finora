<!-- Auswahl einer Kategorie, Unterkategorien unter ihrer Oberkategorie. -->
<script lang="ts">
  import { t } from '$lib/i18n/index.svelte';
  import { categoryName, childCategories, topCategories } from '$lib/ledger.svelte';

  let {
    value = $bindable(''),
    id,
    noneLabel,
    extra,
    onchange,
    compact = false
  }: {
    value?: string;
    id?: string;
    /** Text für „keine Kategorie“; `null` blendet die Option aus. */
    noneLabel?: string | null;
    /** Zusätzliche Optionen am Anfang, z. B. „Alle Kategorien“ */
    extra?: { value: string; label: string }[];
    onchange?: (value: string) => void;
    compact?: boolean;
  } = $props();
</script>

<select {id} class:compact bind:value onchange={(e) => onchange?.(e.currentTarget.value)}>
  {#each extra ?? [] as o}<option value={o.value}>{o.label}</option>{/each}
  {#if noneLabel !== null}<option value={extra ? 'none' : ''}>{noneLabel ?? t('category.none')}</option>{/if}
  {#each topCategories() as top (top.id)}
    {@const children = childCategories(top.id)}
    {#if children.length}
      <optgroup label={categoryName(top)}>
        <option value={top.id}>{categoryName(top)} · {t('category.general')}</option>
        {#each children as c (c.id)}<option value={c.id}>{categoryName(c)}</option>{/each}
      </optgroup>
    {:else}
      <option value={top.id}>{categoryName(top)}</option>
    {/if}
  {/each}
</select>

<style>
  select {
    min-width: 0;
    max-width: 100%;
  }

  .compact {
    height: 32px;
    font-size: var(--text-s);
  }
</style>
