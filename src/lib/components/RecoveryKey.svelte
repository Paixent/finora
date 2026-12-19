<!-- Zeigt den Wiederherstellungsschlüssel in gut lesbaren Fünfergruppen. -->
<script lang="ts">
  let { value }: { value: string } = $props();
  const groups = $derived(value.split('-'));
</script>

<div class="key" aria-label={value}>
  {#each groups as group}
    <span>{group}</span>
  {/each}
</div>

<style>
  .key {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px 8px;
    padding: 18px;
    border-radius: var(--radius-m);
    background: var(--surface);
    border: 1px solid var(--line-strong);
    font-family: 'Cascadia Mono', 'SF Mono', Consolas, Menlo, monospace;
    font-size: 19px;
    letter-spacing: 0.08em;
    user-select: all;
  }

  span {
    padding: 4px 0;
    text-align: center;
    border-bottom: 1px solid var(--line);
  }
</style>
