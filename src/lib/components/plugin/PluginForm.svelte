<!--
  Formular eines Plugins. Beim Absenden gehen alle Felder als `values` an das Plugin:
  Beträge in Cent, Zahlen als Zahl, Häkchen als true/false, sonst Text.
-->
<script lang="ts">
  import { t } from '$lib/i18n/index.svelte';
  import { moneyInput, parseMoney } from '$lib/ledger.svelte';
  import PluginButton from './PluginButton.svelte';
  import { arr, num, pluginContext, rec, str } from './context';

  let { node }: { node: Record<string, unknown> } = $props();

  const ctx = pluginContext();
  const uid = `pf-${Math.random().toString(36).slice(2, 8)}`;
  const KINDS = ['text', 'textarea', 'money', 'number', 'date', 'month', 'select', 'checkbox'];

  type Field = {
    name: string;
    label: string;
    kind: string;
    required: boolean;
    placeholder: string;
    hint: string | null;
    options: { value: string; label: string }[];
    suggestions: string[];
    min: number | null;
    max: number | null;
    value: unknown;
  };

  const fields = $derived<Field[]>(
    arr(node.fields)
      .slice(0, 40)
      .map(rec)
      .filter((f) => str(f.name))
      .map((f) => ({
        name: str(f.name)!,
        label: str(f.label) ?? '',
        kind: KINDS.includes(str(f.kind) ?? '') ? str(f.kind)! : 'text',
        required: f.required === true,
        placeholder: str(f.placeholder) ?? '',
        hint: str(f.hint),
        options: arr(f.options)
          .map(rec)
          .map((o) => ({ value: String(o.value ?? ''), label: str(o.label) ?? String(o.value ?? '') })),
        suggestions: arr(f.suggestions).filter((s): s is string => typeof s === 'string').slice(0, 200),
        min: num(f.min),
        max: num(f.max),
        value: f.value
      }))
  );

  /** Eingaben als Text (Häkchen als boolean). */
  let inputs = $state<Record<string, string | boolean>>({});
  let missing = $state<string[]>([]);
  let invalid = $state<string[]>([]);

  // Jede neue Antwort des Plugins setzt die Felder neu (das Plugin gibt bei Fehlern die Eingaben zurück).
  $effect(() => {
    const next: Record<string, string | boolean> = {};
    for (const f of fields) {
      if (f.kind === 'checkbox') next[f.name] = f.value === true;
      else if (f.kind === 'money') next[f.name] = typeof f.value === 'number' ? moneyInput(f.value) : '';
      else if (f.kind === 'number') next[f.name] = typeof f.value === 'number' ? String(f.value) : '';
      else next[f.name] = typeof f.value === 'string' ? f.value : f.value == null ? '' : String(f.value);
      if (f.kind === 'select' && next[f.name] === '' && f.options.length && f.required) next[f.name] = f.options[0].value;
    }
    inputs = next;
    missing = [];
    invalid = [];
  });

  const txt = (name: string) => (typeof inputs[name] === 'string' ? (inputs[name] as string) : '');
  function set(name: string, value: string) {
    inputs[name] = value;
    missing = missing.filter((m) => m !== name);
    invalid = invalid.filter((m) => m !== name);
  }

  function values(): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    for (const f of fields) {
      const v = inputs[f.name];
      if (f.kind === 'checkbox') out[f.name] = v === true;
      else if (f.kind === 'money') out[f.name] = typeof v === 'string' && v.trim() ? parseMoney(v) : null;
      else if (f.kind === 'number') out[f.name] = typeof v === 'string' && v.trim() && Number.isFinite(Number(v)) ? Number(v) : null;
      else out[f.name] = typeof v === 'string' ? v : '';
    }
    return out;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    const submitBtn = rec(node.submit);
    const action = str(submitBtn.action);
    if (!action || ctx.busy()) return;
    const v = values();
    missing = fields.filter((f) => f.required && f.kind !== 'checkbox' && (v[f.name] === null || v[f.name] === '')).map((f) => f.name);
    invalid = fields
      .filter((f) => (f.kind === 'money' || f.kind === 'number') && typeof inputs[f.name] === 'string' && (inputs[f.name] as string).trim() && v[f.name] === null)
      .map((f) => f.name);
    if (missing.length || invalid.length) {
      document.getElementById(`${uid}-${missing[0] ?? invalid[0]}`)?.focus();
      return;
    }
    await ctx.act(action, submitBtn.payload ?? null, v);
  }
</script>

<form class="pform" onsubmit={submit} novalidate>
  {#each fields as f (f.name)}
    {@const id = `${uid}-${f.name}`}
    {#if f.kind === 'checkbox'}
      <label class="check">
        <input type="checkbox" {id} checked={inputs[f.name] === true} onchange={(e) => (inputs[f.name] = e.currentTarget.checked)} />
        <span>{f.label}{#if f.hint}<small class="muted">{f.hint}</small>{/if}</span>
      </label>
    {:else}
      <div class="field" class:wide={f.kind === 'textarea'}>
        <label for={id}>{f.label}{#if f.required}<span class="req" aria-hidden="true"> *</span>{/if}</label>
        {#if f.kind === 'textarea'}
          <textarea {id} rows="3" placeholder={f.placeholder} value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name)}></textarea>
        {:else if f.kind === 'select'}
          <select {id} value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)}>
            {#if !f.required}<option value="">–</option>{/if}
            {#each f.options as o}<option value={o.value}>{o.label}</option>{/each}
          </select>
        {:else if f.kind === 'money'}
          <input {id} type="text" inputmode="decimal" class="money" placeholder={f.placeholder || '0,00'} value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name) || invalid.includes(f.name)} />
        {:else if f.kind === 'number'}
          <input {id} type="number" min={f.min ?? undefined} max={f.max ?? undefined} placeholder={f.placeholder} value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name) || invalid.includes(f.name)} />
        {:else if f.kind === 'date'}
          <input {id} type="date" value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name)} />
        {:else if f.kind === 'month'}
          <input {id} type="month" value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name)} />
        {:else}
          <input {id} type="text" placeholder={f.placeholder} list={f.suggestions.length ? `${id}-list` : undefined} value={txt(f.name)} oninput={(e) => set(f.name, e.currentTarget.value)} aria-invalid={missing.includes(f.name)} />
          {#if f.suggestions.length}
            <datalist id={`${id}-list`}>{#each f.suggestions as s}<option value={s}></option>{/each}</datalist>
          {/if}
        {/if}
        {#if missing.includes(f.name)}
          <small class="err">{t('plugins.form.required')}</small>
        {:else if invalid.includes(f.name)}
          <small class="err">{t('plugins.form.invalid')}</small>
        {:else if f.hint}
          <small class="muted">{f.hint}</small>
        {/if}
      </div>
    {/if}
  {/each}

  <div class="buttons">
    {#each arr(node.secondary).map(rec) as b}<PluginButton button={b} {values} />{/each}
    <button type="submit" class="btn" class:primary={str(rec(node.submit).style) !== 'ghost'} disabled={ctx.busy()}>
      {str(rec(node.submit).label) ?? t('common.save')}
    </button>
  </div>
</form>

<style>
  .pform {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px 16px;
  }

  .field {
    display: grid;
    gap: 6px;
    align-content: start;
  }

  .field.wide,
  .check,
  .buttons {
    grid-column: 1 / -1;
  }

  label {
    font-size: var(--text-s);
    font-weight: 600;
  }

  .req {
    color: var(--danger);
  }

  input,
  select,
  textarea {
    width: 100%;
  }

  input[type='month'] {
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-s);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
  }

  .money {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  [aria-invalid='true'] {
    border-color: var(--danger);
  }

  small {
    font-size: var(--text-xs);
  }

  .check small {
    display: block;
  }

  .err {
    color: var(--danger);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }

  @media (max-width: 640px) {
    .pform {
      grid-template-columns: 1fr;
    }
  }
</style>
