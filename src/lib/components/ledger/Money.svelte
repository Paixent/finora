<!-- Betrag in Cent, Eingänge grün. -->
<script lang="ts">
  import { formatMoney } from '$lib/ledger.svelte';

  let {
    cents,
    currency = 'EUR',
    sign = true,
    strong = false
  }: { cents: number; currency?: string; sign?: boolean; strong?: boolean } = $props();
</script>

<span class="money" class:in={cents > 0} class:strong>{formatMoney(cents, currency, sign)}</span>

<style>
  .money {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .in {
    color: var(--ok);
  }

  .strong {
    font-weight: 650;
  }
</style>
