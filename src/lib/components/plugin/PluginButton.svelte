<!-- Schaltfläche eines Plugins: schickt eine Aktion oder wechselt die Seite. -->
<script lang="ts">
  import Icon from '../Icon.svelte';
  import { pluginContext, str } from './context';

  let {
    button,
    small = false,
    values
  }: { button: Record<string, unknown>; small?: boolean; values?: () => Record<string, unknown> } = $props();

  const ctx = pluginContext();
  const style = $derived(str(button.style));
  const icon = $derived(str(button.icon));
  const label = $derived(str(button.label) ?? '');

  async function run() {
    const confirm = str(button.confirm);
    if (confirm && !(await ctx.confirm(confirm))) return;
    const target = str(button.navigate);
    if (target) ctx.navigate(target);
    else {
      const action = str(button.action);
      if (action) await ctx.act(action, button.payload ?? null, values?.());
    }
  }
</script>

<button
  type="button"
  class="btn"
  class:small
  class:primary={style === 'primary'}
  class:ghost={style === 'ghost'}
  class:danger={style === 'danger'}
  disabled={button.disabled === true || ctx.busy()}
  onclick={run}
>
  {#if icon}<Icon name={icon} size={16} />{/if}{label}
</button>
