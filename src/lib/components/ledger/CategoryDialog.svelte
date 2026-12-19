<!-- Kategorie anlegen oder bearbeiten (Name, Farbe, Oberkategorie, Art). -->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { categoryName, childCategories, ledger, refreshCategories, topCategories } from '$lib/ledger.svelte';
  import type { Category, CategoryKind } from '$lib/types';
  import Dialog from '../Dialog.svelte';
  import InfoTip from '../InfoTip.svelte';

  let {
    open = $bindable(false),
    cat = null,
    parentId = null,
    onsaved
  }: {
    open?: boolean;
    cat?: Category | null;
    /** Für eine neue Unterkategorie */
    parentId?: string | null;
    onsaved?: () => void;
  } = $props();

  const COLORS = ['#e8590c', '#d6336c', '#ae3ec9', '#7048e8', '#4263eb', '#1c7ed6', '#0ca678', '#2f9e44', '#f08c00', '#495057'];

  let name = $state('');
  let parent = $state('');
  let kind = $state<CategoryKind>('expense');
  let color = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  $effect(() => {
    if (!open) return;
    error = null;
    confirmDelete = false;
    name = cat ? (cat.name ?? categoryName(cat)) : '';
    parent = cat?.parentId ?? parentId ?? '';
    kind = cat?.kind ?? 'expense';
    color = cat?.color ?? null;
  });

  const translated = $derived(cat?.builtinKey ? t(`category.${cat.builtinKey}`) : null);
  const hasChildren = $derived(!!cat && childCategories(cat.id).length > 0);
  const parents = $derived(topCategories().filter((c) => c.id !== cat?.id));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      const keepTranslation = !!cat?.builtinKey && !cat.name && name.trim() === translated;
      await api.saveCategory({
        id: cat?.id ?? null,
        parentId: parent || null,
        name: keepTranslation ? null : name,
        kind,
        color: parent ? null : color
      });
      await refreshCategories();
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function resetName() {
    if (!cat) return;
    await api.resetCategoryName(cat.id);
    await refreshCategories();
    name = translated ?? name;
  }

  async function remove() {
    if (!cat) return;
    busy = true;
    try {
      await api.deleteCategory(cat.id);
      await refreshCategories();
      onsaved?.();
      open = false;
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={cat ? t('categories.edit') : parentId ? t('categories.addSub') : t('categories.add')}>
  <form id="cat-form" onsubmit={save}>
    <label class="field">
      <span>{t('categories.field.name')}</span>
      <input type="text" bind:value={name} required maxlength="60" />
      {#if cat?.builtinKey && cat.name}
        <button type="button" class="link-btn small" onclick={resetName}>{t('categories.resetName', { name: translated ?? '' })}</button>
      {/if}
    </label>
    <label class="field">
      <span>{t('categories.field.parent')}</span>
      <select bind:value={parent} disabled={hasChildren}>
        <option value="">{t('categories.field.parentNone')}</option>
        {#each parents as p (p.id)}<option value={p.id}>{categoryName(p)}</option>{/each}
      </select>
      {#if hasChildren}<small class="muted">{t('categories.field.parentLocked')}</small>{/if}
    </label>
    {#if !parent}
      <div class="field">
        <span class="with-info">
          <span>{t('categories.field.kind')}</span>
          <InfoTip topic={t('categories.field.kind')} text={t('categories.field.kind.info')} />
        </span>
        <select bind:value={kind}>
          {#each ['expense', 'income', 'transfer'] as k}<option value={k}>{t(`categories.kind.${k}`)}</option>{/each}
        </select>
      </div>
      <div class="field">
        <span>{t('categories.field.color')}</span>
        <div class="colors" role="radiogroup" aria-label={t('categories.field.color')}>
          {#each COLORS as c}
            <button
              type="button"
              role="radio"
              aria-checked={color === c}
              aria-label={c}
              class:active={color === c}
              style:background={c}
              onclick={() => (color = c)}
            ></button>
          {/each}
        </div>
      </div>
    {/if}
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}
  </form>

  {#snippet footer()}
    {#if cat}
      {#if confirmDelete}
        <span class="confirm">
          {t('categories.delete.confirm', { count: cat.transactionCount, rules: cat.ruleCount })}
        </span>
        <button class="btn" type="button" onclick={() => (confirmDelete = false)}>{t('common.cancel')}</button>
        <button class="btn danger" type="button" disabled={busy} onclick={remove}>{t('common.delete')}</button>
      {:else}
        <button class="btn ghost left" type="button" onclick={() => (confirmDelete = true)}>{t('common.delete')}</button>
      {/if}
    {/if}
    {#if !confirmDelete}
      <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
      <button class="btn primary" type="submit" form="cat-form" disabled={busy || !ledger.loaded}>{t('common.save')}</button>
    {/if}
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
  }

  .field {
    display: grid;
    gap: 5px;
    font-size: var(--text-s);
    font-weight: 560;
    color: var(--ink-2);
  }

  .field input,
  .field select {
    width: 100%;
    font-weight: 400;
    color: var(--ink);
  }

  .with-info {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .small {
    justify-self: start;
    font-size: var(--text-xs);
    font-weight: 400;
  }

  .colors {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .colors button {
    width: 26px;
    height: 26px;
    padding: 0;
    border: 2px solid var(--surface);
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--line-strong);
    cursor: pointer;
  }

  .colors button.active {
    box-shadow: 0 0 0 2px var(--ink);
  }

  .left {
    margin-right: auto;
    color: var(--danger);
  }

  .confirm {
    margin-right: auto;
    max-width: 55%;
    font-size: var(--text-s);
    color: var(--danger);
  }
</style>
