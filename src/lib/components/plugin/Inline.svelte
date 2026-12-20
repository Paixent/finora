<!--
  Inline-Wert eines Plugins: Text, Betrag, Datum, Monat, Prozent, Zahl, hervorgehoben
  oder eine Liste davon. Alles erscheint als Text, nie als HTML.
-->
<script lang="ts">
  import Self from './Inline.svelte';
  import { i18n } from '$lib/i18n/index.svelte';
  import { formatDay, formatMoney, monthLabel } from '$lib/ledger.svelte';
  import { num, rec, str } from './context';

  let { value, depth = 0 }: { value: unknown; depth?: number } = $props();

  const o = $derived(value && typeof value === 'object' && !Array.isArray(value) ? rec(value) : null);

  function formatNumber(v: number) {
    return new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 2 }).format(v);
  }

  function formatPercent(v: number, sign: boolean) {
    return new Intl.NumberFormat(i18n.locale, {
      style: 'percent',
      maximumFractionDigits: 1,
      signDisplay: sign ? 'exceptZero' : 'auto'
    }).format(v / 100);
  }

  const validDay = (s: string | null) => (s && /^\d{4}-\d{2}-\d{2}$/.test(s) ? s : null);
  const validMonth = (s: string | null) => (s && /^\d{4}-(0[1-9]|1[0-2])$/.test(s) ? s : null);
</script>

{#if typeof value === 'string'}{value}{:else if typeof value === 'number'}{formatNumber(value)}{:else if Array.isArray(value) && depth < 6}{#each value.slice(0, 50) as v}<Self value={v} depth={depth + 1} />{/each}{:else if o}{#if num(o.money) !== null}<span class="money">{formatMoney(num(o.money)!, 'EUR', o.sign === true)}</span>{:else if validDay(str(o.date))}{formatDay(str(o.date))}{:else if validMonth(str(o.month))}{monthLabel(str(o.month)!)}{:else if num(o.percent) !== null}{formatPercent(num(o.percent)!, o.sign === true)}{:else if num(o.number) !== null}{formatNumber(num(o.number)!)}{:else if 'strong' in o && depth < 6}<strong><Self value={o.strong} depth={depth + 1} /></strong>{/if}{/if}

<style>
  .money {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
