<!-- Kategorien (mit Unterkategorien) und die Regeln, die Buchungen automatisch zuordnen. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { replaceState } from '$app/navigation';
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { categoryColor, categoryName, categoryPath, childCategories, formatMoney, ledger, refreshCategories, topCategories } from '$lib/ledger.svelte';
  import type { Category, CategoryKind, Rule } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import CategoryDialog from '$lib/components/ledger/CategoryDialog.svelte';
  import CategoryPill from '$lib/components/ledger/CategoryPill.svelte';
  import RuleDialog from '$lib/components/ledger/RuleDialog.svelte';

  let tab = $state<'categories' | 'rules'>('categories');
  let rules = $state<Rule[]>([]);
  let rulesLoaded = $state(false);
  let showBuiltin = $state(false);
  let notice = $state<string | null>(null);
  let error = $state<string | null>(null);
  let applying = $state(false);

  let catOpen = $state(false);
  let catCurrent = $state<Category | null>(null);
  let catParent = $state<string | null>(null);
  let ruleOpen = $state(false);
  let ruleCurrent = $state<Rule | null>(null);

  const kinds: CategoryKind[] = ['expense', 'income', 'transfer'];
  const groups = $derived(kinds.map((kind) => ({ kind, items: topCategories().filter((c) => c.kind === kind) })));
  const own = $derived(rules.filter((r) => !r.builtin));
  const builtin = $derived(rules.filter((r) => r.builtin));

  onMount(() => {
    if (new URLSearchParams(location.search).get('tab') === 'regeln') tab = 'rules';
    loadRules();
  });

  async function loadRules() {
    try {
      rules = await api.rules();
      rulesLoaded = true;
    } catch (err) {
      error = errorText(err);
    }
  }

  function switchTab(next: 'categories' | 'rules') {
    tab = next;
    notice = null;
    replaceState(next === 'rules' ? '?tab=regeln' : location.pathname, {});
  }

  function editCategory(c: Category | null, parentId: string | null = null) {
    catCurrent = c;
    catParent = parentId;
    catOpen = true;
  }

  function editRule(r: Rule | null) {
    ruleCurrent = r;
    ruleOpen = true;
  }

  async function ruleSaved(changed: number) {
    await loadRules();
    notice = changed ? t('rules.applied', { count: changed }) : null;
  }

  async function toggle(r: Rule) {
    error = null;
    try {
      await api.saveRule({ ...r, enabled: !r.enabled });
      const changed = r.enabled ? 0 : await api.applyRules();
      await Promise.all([loadRules(), refreshCategories()]);
      notice = changed ? t('rules.applied', { count: changed }) : null;
    } catch (err) {
      error = errorText(err);
    }
  }

  async function applyAll() {
    applying = true;
    error = null;
    try {
      const changed = await api.applyRules();
      await refreshCategories();
      notice = changed ? t('rules.applied', { count: changed }) : t('rules.appliedNone');
    } catch (err) {
      error = errorText(err);
    } finally {
      applying = false;
    }
  }

  function quote(r: Rule): string {
    return r.field === 'iban' ? r.pattern.replace(/(.{4})/g, '$1 ').trim() : r.pattern;
  }

  function extras(r: Rule): string[] {
    const out: string[] = [];
    if (r.direction) out.push(t(`rules.direction.${r.direction}`));
    if (r.amountMin != null && r.amountMax != null) {
      out.push(t('rules.amountBetween', { min: formatMoney(r.amountMin), max: formatMoney(r.amountMax) }));
    } else if (r.amountMin != null) {
      out.push(t('rules.amountMin', { min: formatMoney(r.amountMin) }));
    } else if (r.amountMax != null) {
      out.push(t('rules.amountMax', { max: formatMoney(r.amountMax) }));
    }
    if (r.priority) out.push(t('rules.priorityShort', { priority: r.priority }));
    return out;
  }

  // Standardregeln nach Kategorie gruppiert, damit die lange Liste übersichtlich bleibt.
  const builtinGroups = $derived.by(() => {
    const map = new Map<string, Rule[]>();
    for (const r of builtin) map.set(r.categoryId, [...(map.get(r.categoryId) ?? []), r]);
    return [...map.entries()]
      .map(([id, items]) => ({ id, label: categoryPath(id), items }))
      .sort((a, b) => a.label.localeCompare(b.label));
  });
</script>

<header class="head">
  <div>
    <h1>{t('categories.title')}</h1>
    <p class="muted">{t('categories.intro')}</p>
  </div>
  <div class="actions">
    {#if tab === 'categories'}
      <button class="btn primary" onclick={() => editCategory(null)}><Icon name="plus" size={16} />{t('categories.add')}</button>
    {:else}
      <button class="btn" disabled={applying} onclick={applyAll}><Icon name="wand" size={16} />{t('rules.applyNow')}</button>
      <button class="btn primary" onclick={() => editRule(null)}><Icon name="plus" size={16} />{t('rules.add')}</button>
    {/if}
  </div>
</header>

<div class="tabs" role="tablist">
  <button role="tab" aria-selected={tab === 'categories'} class:active={tab === 'categories'} onclick={() => switchTab('categories')}>
    <Icon name="tag" size={16} />{t('categories.tab')}
    <span class="count">{ledger.categories.length}</span>
  </button>
  <button role="tab" aria-selected={tab === 'rules'} class:active={tab === 'rules'} onclick={() => switchTab('rules')}>
    <Icon name="wand" size={16} />{t('rules.tab')}
    {#if rulesLoaded}<span class="count">{rules.filter((r) => r.enabled).length}</span>{/if}
  </button>
</div>

{#if error}<p class="notice error" role="alert"><Icon name="alert" size={16} />{error}</p>{/if}
{#if notice}<p class="notice ok" role="status"><Icon name="check" size={16} />{notice}</p>{/if}

{#if tab === 'categories'}
  {#each groups as g (g.kind)}
    {#if g.items.length}
      <section class="group">
        <h2>{t(`categories.kind.${g.kind}`)}</h2>
        <ul class="tree">
          {#each g.items as c (c.id)}
            {@const kids = childCategories(c.id)}
            <li class="top">
              <div class="row">
                <span class="swatch" style:background={categoryColor(c.id)}></span>
                <button class="name link-btn" onclick={() => editCategory(c)}>{categoryName(c)}</button>
                <span class="meta">
                  {#if c.transactionCount}
                    <a href={`/umsaetze?kategorie=${c.id}&zeitraum=all`}>{t('categories.txCount', { count: c.transactionCount })}</a>
                  {/if}
                  {#if c.ruleCount}<span class="muted">{t('categories.ruleCount', { count: c.ruleCount })}</span>{/if}
                </span>
                <span class="row-actions">
                  <button class="icon-btn" title={t('categories.addSub')} aria-label={t('categories.addSub')} onclick={() => editCategory(null, c.id)}>
                    <Icon name="plus" size={16} />
                  </button>
                  <button class="icon-btn" title={t('categories.edit')} aria-label={t('categories.edit')} onclick={() => editCategory(c)}>
                    <Icon name="edit" size={16} />
                  </button>
                </span>
              </div>
              {#if kids.length}
                <ul class="kids">
                  {#each kids as k (k.id)}
                    <li>
                      <div class="row">
                        <span class="branch" aria-hidden="true"></span>
                        <button class="name link-btn" onclick={() => editCategory(k)}>{categoryName(k)}</button>
                        <span class="meta">
                          {#if k.transactionCount}
                            <a href={`/umsaetze?kategorie=${k.id}&zeitraum=all`}>{t('categories.txCount', { count: k.transactionCount })}</a>
                          {/if}
                          {#if k.ruleCount}<span class="muted">{t('categories.ruleCount', { count: k.ruleCount })}</span>{/if}
                        </span>
                        <span class="row-actions">
                          <button class="icon-btn" title={t('categories.edit')} aria-label={t('categories.edit')} onclick={() => editCategory(k)}>
                            <Icon name="edit" size={16} />
                          </button>
                        </span>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/each}
{:else}
  <p class="explain"><Icon name="info" size={16} />{t('rules.intro')}</p>

  <section class="group">
    <h2>{t('rules.own')}</h2>
    {#if !rulesLoaded}
      <p class="muted">…</p>
    {:else if own.length}
      <ul class="rules">
        {#each own as r (r.id)}
          {@render ruleRow(r)}
        {/each}
      </ul>
    {:else}
      <div class="empty-rules">
        <p>{t('rules.ownEmpty')}</p>
        <button class="btn" onclick={() => editRule(null)}><Icon name="plus" size={16} />{t('rules.add')}</button>
      </div>
    {/if}
  </section>

  {#if builtin.length}
    <section class="group">
      <button class="disclosure" aria-expanded={showBuiltin} onclick={() => (showBuiltin = !showBuiltin)}>
        <span class="chev" class:open={showBuiltin}><Icon name="arrow" size={14} /></span>
        <h2>{t('rules.builtin', { count: builtin.length })}</h2>
      </button>
      <p class="muted small">{t('rules.builtinHint')}</p>
      {#if showBuiltin}
        {#each builtinGroups as g (g.id)}
          <h3><CategoryPill id={g.id} path /></h3>
          <ul class="rules">
            {#each g.items as r (r.id)}
              {@render ruleRow(r, false)}
            {/each}
          </ul>
        {/each}
      {/if}
    </section>
  {/if}
{/if}

{#snippet ruleRow(r: Rule, showCategory = true)}
  <li class:off={!r.enabled}>
    <label class="switch" title={t('rules.field.enabled')}>
      <input type="checkbox" checked={r.enabled} onchange={() => toggle(r)} aria-label={t('rules.field.enabled')} />
      <span></span>
    </label>
    <button class="rule-text" onclick={() => editRule(r)}>
      <span>
        {t(`rules.field.${r.field}`)}
        <span class="muted">{t(`rules.op.${r.operator}`)}</span>
        <strong>„{quote(r)}“</strong>
      </span>
      {#each extras(r) as x}<span class="tag">{x}</span>{/each}
    </button>
    {#if showCategory}
      <span class="target"><Icon name="arrow" size={14} /><CategoryPill id={r.categoryId} path /></span>
    {/if}
    <button class="icon-btn" title={t('rules.edit')} aria-label={t('rules.edit')} onclick={() => editRule(r)}>
      <Icon name="edit" size={16} />
    </button>
  </li>
{/snippet}

<CategoryDialog bind:open={catOpen} cat={catCurrent} parentId={catParent} />
<RuleDialog bind:open={ruleOpen} rule={ruleCurrent} onsaved={ruleSaved} />

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 20px;
  }

  .head p {
    margin-top: 6px;
    max-width: 60ch;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex: none;
  }

  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 20px;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    margin-bottom: -1px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--ink-2);
    font: inherit;
    font-weight: 560;
    cursor: pointer;
  }

  .tabs button.active {
    border-bottom-color: var(--accent);
    color: var(--ink);
  }

  .count {
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: var(--text-xs);
    color: var(--ink-2);
  }

  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    margin-bottom: 16px;
    border-radius: var(--radius-m);
    font-size: var(--text-s);
  }

  .notice.ok {
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    color: var(--ok);
  }

  .notice.error {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .group {
    margin-bottom: 28px;
  }

  .group h2 {
    margin-bottom: 8px;
    font-size: var(--text-s);
    font-weight: 650;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-3);
  }

  .tree,
  .kids,
  .rules {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .tree {
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
    overflow: hidden;
  }

  .tree > li + li {
    border-top: 1px solid var(--line);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 0 10px 0 16px;
  }

  .kids .row {
    min-height: 38px;
    padding-left: 22px;
  }

  .row:hover {
    background: var(--surface-2);
  }

  .swatch {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 4px;
  }

  .branch {
    flex: none;
    width: 12px;
    height: 12px;
    margin-top: -12px;
    border-left: 1px solid var(--line-strong);
    border-bottom: 1px solid var(--line-strong);
    border-bottom-left-radius: 4px;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    text-decoration: none;
    font-weight: 560;
  }

  .kids .name {
    font-weight: 450;
    color: var(--ink-2);
  }

  .meta {
    display: flex;
    gap: 12px;
    margin-left: auto;
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .meta a {
    text-decoration: none;
  }

  .row-actions {
    display: flex;
    gap: 2px;
    min-width: 64px;
    justify-content: flex-end;
    opacity: 0.35;
    transition: opacity 0.15s;
  }

  .row:hover .row-actions,
  .row:focus-within .row-actions {
    opacity: 1;
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .icon-btn:hover {
    background: var(--line);
    color: var(--ink);
  }

  .explain {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    max-width: 75ch;
    margin-bottom: 22px;
    color: var(--ink-2);
    font-size: var(--text-s);
  }

  .explain :global(svg) {
    flex: none;
    margin-top: 2px;
  }

  .rules {
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
    overflow: hidden;
  }

  .rules li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 4px 10px 4px 14px;
  }

  .rules li + li {
    border-top: 1px solid var(--line);
  }

  .rules li.off .rule-text,
  .rules li.off .target {
    opacity: 0.5;
  }

  .rule-text {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    flex: 1;
    min-width: 0;
    padding: 6px 0;
    border: 0;
    background: none;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .rule-text strong {
    font-weight: 600;
    word-break: break-word;
  }

  .tag {
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: var(--text-xs);
    color: var(--ink-2);
  }

  .target {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    max-width: 38%;
    color: var(--ink-3);
  }

  .switch {
    position: relative;
    flex: none;
    width: 34px;
    height: 20px;
    cursor: pointer;
  }

  .switch input {
    position: absolute;
    inset: 0;
    opacity: 0;
    margin: 0;
    cursor: pointer;
  }

  .switch span {
    position: absolute;
    inset: 0;
    border-radius: 999px;
    background: var(--line-strong);
    transition: background 0.15s;
    pointer-events: none;
  }

  .switch span::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--surface);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.25);
    transition: transform 0.15s;
  }

  .switch input:checked + span {
    background: var(--accent);
  }

  .switch input:checked + span::after {
    transform: translateX(14px);
  }

  .switch input:focus-visible + span {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .empty-rules {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 18px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
    color: var(--ink-2);
  }

  .disclosure {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .disclosure h2 {
    margin: 0;
  }

  .chev {
    display: grid;
    color: var(--ink-3);
    transition: transform 0.15s;
  }

  .chev.open {
    transform: rotate(90deg);
  }

  .small {
    margin: 4px 0 12px;
    font-size: var(--text-xs);
  }

  h3 {
    margin: 16px 0 6px;
    font-size: var(--text-s);
  }
</style>
