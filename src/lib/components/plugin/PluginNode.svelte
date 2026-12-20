<!--
  Zeichnet einen Baustein eines Plugins im Stil der App. Unbekannte Bausteine
  werden übersprungen. Texte erscheinen immer als Text.
-->
<script lang="ts">
  import Self from './PluginNode.svelte';
  import Dialog from '../Dialog.svelte';
  import Icon from '../Icon.svelte';
  import { formatMoney } from '$lib/ledger.svelte';
  import Inline from './Inline.svelte';
  import PluginButton from './PluginButton.svelte';
  import PluginForm from './PluginForm.svelte';
  import { arr, num, pluginContext, rec, str, tone } from './context';

  let { node, depth = 0 }: { node: Record<string, unknown>; depth?: number } = $props();

  const ctx = pluginContext();
  const type = $derived(depth > 10 ? '' : str(node.type) ?? '');
  const children = $derived(arr(node.children).slice(0, 100).map(rec));
  const actions = $derived(arr(node.actions).slice(0, 8).map(rec));

  function percent(value: number, max: number) {
    if (max <= 0) return value > 0 ? 100 : 0;
    return Math.max(0, Math.min(100, (value / max) * 100));
  }

  const barMax = $derived(
    Math.max(1, ...arr(node.items).map((i) => Math.abs(num(rec(i).value) ?? 0)))
  );

  let dialogOpen = $state(true);
  // Jede neue Antwort zeigt den Dialog wieder, solange das Plugin ihn schickt.
  $effect(() => {
    void node;
    dialogOpen = true;
  });
</script>

{#if type === 'heading'}
  <div class="p-heading">
    <h2><Inline value={node.text} /></h2>
    {#if node.subtitle}<p class="muted"><Inline value={node.subtitle} /></p>{/if}
  </div>
{:else if type === 'text'}
  <p class="p-text {tone(node.tone) ?? ''}"><Inline value={node.text} /></p>
{:else if type === 'notice'}
  <p class="p-notice {tone(node.tone) ?? 'info'}" role={tone(node.tone) === 'danger' ? 'alert' : undefined}>
    <Icon name={tone(node.tone) === 'danger' || tone(node.tone) === 'warn' ? 'alert' : tone(node.tone) === 'ok' ? 'check' : 'info'} size={16} />
    <span><Inline value={node.text} /></span>
  </p>
{:else if type === 'empty'}
  <div class="p-empty">
    <strong><Inline value={node.title} /></strong>
    {#if node.text}<p class="muted"><Inline value={node.text} /></p>{/if}
    {#if actions.length}
      <div class="p-buttons center">{#each actions as b}<PluginButton button={b} />{/each}</div>
    {/if}
  </div>
{:else if type === 'stats'}
  <div class="p-stats" class:compact={ctx.compact}>
    {#each arr(node.items).slice(0, 6).map(rec) as s}
      <div class="p-stat">
        <span class="label">{str(s.label) ?? ''}</span>
        <strong class={tone(s.tone) ?? ''}><Inline value={s.value} /></strong>
        {#if s.note}<span class="muted note"><Inline value={s.note} /></span>{/if}
      </div>
    {/each}
  </div>
{:else if type === 'section'}
  <section class="p-section">
    {#if node.title || actions.length}
      <div class="p-section-head">
        <h3><Inline value={node.title} /></h3>
        {#if actions.length}
          <div class="p-buttons">{#each actions as b}<PluginButton button={b} small />{/each}</div>
        {/if}
      </div>
    {/if}
    <div class="p-stack">
      {#each children as c}<Self node={c} depth={depth + 1} />{/each}
    </div>
  </section>
{:else if type === 'columns'}
  <div class="p-columns">
    {#each children.slice(0, 3) as c}<div class="p-stack"><Self node={c} depth={depth + 1} /></div>{/each}
  </div>
{:else if type === 'divider'}
  <hr class="p-divider" />
{:else if type === 'list'}
  {@const items = arr(node.items).slice(0, 500).map(rec)}
  {#if items.length}
    <ul class="p-list">
      {#each items as it}
        <li>
          <span class="main">
            <span class="title"><Inline value={it.title} /></span>
            {#if it.subtitle}<span class="muted sub"><Inline value={it.subtitle} /></span>{/if}
          </span>
          {#if it.value !== undefined && it.value !== null}
            <span class="value {tone(it.tone) ?? ''}"><Inline value={it.value} /></span>
          {/if}
          {#if arr(it.actions).length}
            <span class="p-buttons">
              {#each arr(it.actions).slice(0, 4).map(rec) as b}<PluginButton button={b} small />{/each}
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if str(node.empty)}
    <p class="muted p-text">{str(node.empty)}</p>
  {/if}
{:else if type === 'table'}
  {@const cols = arr(node.columns).slice(0, 12).map(rec)}
  {@const rows = arr(node.rows).slice(0, 1000).map(rec)}
  {@const hasActions = rows.some((r) => arr(r.actions).length > 0)}
  {#if rows.length}
    <div class="p-table-wrap">
      <table class="p-table">
        <thead>
          <tr>
            {#each cols as c}<th class:end={str(c.align) === 'end'}>{str(c.label) ?? ''}</th>{/each}
            {#if hasActions}<th><span class="visually-hidden">–</span></th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each rows as r}
            <tr>
              {#each cols as c, i}<td class:end={str(c.align) === 'end'}><Inline value={arr(r.cells)[i]} /></td>{/each}
              {#if hasActions}
                <td class="end">
                  <span class="p-buttons">
                    {#each arr(r.actions).slice(0, 4).map(rec) as b}<PluginButton button={b} small />{/each}
                  </span>
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if str(node.empty)}
    <p class="muted p-text">{str(node.empty)}</p>
  {/if}
{:else if type === 'progress'}
  {@const value = num(node.value) ?? 0}
  {@const max = num(node.max) ?? 0}
  <div class="p-progress">
    <div class="row">
      <span><Inline value={node.label} /></span>
      {#if node.note}<span class="muted"><Inline value={node.note} /></span>{/if}
    </div>
    <div class="track {tone(node.tone) ?? 'accent'}" role="progressbar" aria-valuemin={0} aria-valuemax={max} aria-valuenow={value}>
      <span class="fill" style:width={`${percent(value, max)}%`}></span>
    </div>
  </div>
{:else if type === 'bars'}
  <ul class="p-bars">
    {#each arr(node.items).slice(0, 50).map(rec) as b}
      {@const value = num(b.value) ?? 0}
      <li>
        <span class="label">{str(b.label) ?? ''}</span>
        <span class="track {tone(b.tone) ?? 'accent'}"><span class="fill" style:width={`${percent(Math.abs(value), barMax)}%`}></span></span>
        <span class="amount">{formatMoney(value)}</span>
        {#if b.note}<span class="muted note"><Inline value={b.note} /></span>{/if}
      </li>
    {/each}
  </ul>
{:else if type === 'buttons'}
  <div class="p-buttons">{#each arr(node.items).slice(0, 8).map(rec) as b}<PluginButton button={b} />{/each}</div>
{:else if type === 'form'}
  <PluginForm {node} />
{:else if type === 'dialog'}
  <Dialog
    bind:open={dialogOpen}
    title={str(node.title) ?? ''}
    wide={node.wide === true}
    onclose={() => {
      const close = str(node.close);
      if (close) ctx.act(close);
    }}
  >
    <div class="p-stack">
      {#each children as c}<Self node={c} depth={depth + 1} />{/each}
    </div>
  </Dialog>
{/if}

<style>
  .p-heading h2 {
    font-size: var(--text-l);
  }

  .p-heading p {
    margin-top: 2px;
  }

  .p-text {
    margin: 0;
  }

  .p-text.muted {
    color: var(--ink-2);
  }

  .ok {
    color: var(--ok);
  }

  .warn {
    color: var(--warn);
  }

  .danger {
    color: var(--danger);
  }

  .accent {
    color: var(--accent);
  }

  .p-notice {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-m);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--text-s);
    color: var(--ink);
  }

  .p-notice :global(svg) {
    flex: none;
    margin-top: 1px;
  }

  .p-notice.ok {
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    border-color: transparent;
  }

  .p-notice.warn {
    background: var(--warn-soft);
    border-color: transparent;
  }

  .p-notice.danger {
    background: var(--danger-soft);
    border-color: transparent;
  }

  .p-notice.ok :global(svg),
  .p-notice.warn :global(svg),
  .p-notice.danger :global(svg) {
    color: currentColor;
  }

  .p-notice.warn,
  .p-notice.danger,
  .p-notice.ok {
    color: var(--ink);
  }

  .p-notice.warn :global(svg) {
    color: var(--warn);
  }

  .p-notice.danger :global(svg) {
    color: var(--danger);
  }

  .p-notice.ok :global(svg) {
    color: var(--ok);
  }

  .p-empty {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 32px 24px;
    text-align: center;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
  }

  .p-empty p {
    max-width: 52ch;
  }

  .p-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }

  .p-buttons.center {
    justify-content: center;
    margin-top: 8px;
  }

  .p-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 12px;
  }

  .p-stat {
    display: grid;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .p-stats.compact .p-stat {
    padding: 0;
    border: 0;
    background: none;
  }

  .p-stat .label {
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-2);
  }

  .p-stat strong {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  .p-stats.compact .p-stat strong {
    font-size: var(--text-l);
  }

  .p-stat .note {
    font-size: var(--text-xs);
  }

  .p-section {
    padding: 18px 20px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .p-section-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    margin-bottom: 12px;
  }

  .p-section-head h3 {
    font-size: var(--text-m);
    font-weight: 650;
  }

  .p-stack {
    display: grid;
    gap: 14px;
    min-width: 0;
  }

  .p-columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 16px;
  }

  .p-divider {
    border: 0;
    border-top: 1px solid var(--line);
    margin: 2px 0;
  }

  .p-list {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .p-list li {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }

  .p-list li:first-child {
    border-top: 0;
    padding-top: 2px;
  }

  .p-list .main {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .p-list .title {
    font-weight: 560;
  }

  .p-list .sub {
    font-size: var(--text-s);
  }

  .p-list .value {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .p-table-wrap {
    overflow-x: auto;
  }

  .p-table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
  }

  .p-table th {
    padding: 0 10px 8px;
    text-align: left;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-2);
    border-bottom: 1px solid var(--line);
  }

  .p-table td {
    padding: 9px 10px;
    border-bottom: 1px solid var(--line);
  }

  .p-table tr:last-child td {
    border-bottom: 0;
  }

  .p-table .end {
    text-align: right;
  }

  .p-table td.end .p-buttons {
    justify-content: flex-end;
  }

  .p-progress {
    display: grid;
    gap: 6px;
  }

  .p-progress .row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-size: var(--text-s);
  }

  .track {
    position: relative;
    display: block;
    height: 8px;
    border-radius: 4px;
    background: var(--surface-2);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line);
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 4px;
    background: var(--accent);
  }

  .track.ok .fill {
    background: var(--ok);
  }

  .track.warn .fill {
    background: var(--warn);
  }

  .track.danger .fill {
    background: var(--danger);
  }

  .track.muted .fill {
    background: var(--ink-3);
  }

  /* Alle Zeilen teilen sich die Spalten, damit die Balken gleich lang sind. */
  .p-bars {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: minmax(90px, 30%) 1fr auto;
    gap: 10px 12px;
  }

  .p-bars li {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: minmax(90px, 30%) 1fr auto;
    grid-template-columns: subgrid;
    align-items: center;
    row-gap: 2px;
    font-size: var(--text-s);
  }

  .p-bars .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .p-bars .amount {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    text-align: right;
  }

  .p-bars .note {
    grid-column: 2 / -1;
    font-size: var(--text-xs);
  }
</style>
