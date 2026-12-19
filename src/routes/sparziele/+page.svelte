<!--
  Sparziele und Rücklagen: Töpfe mit Zielbetrag, Datum und Sparrate, Ein- und
  Auszahlungen von Hand, dazu wie viel auf jedem Konto schon verplant ist.
-->
<script lang="ts">
  import { api } from '$lib/api';
  import { errorText } from '$lib/app.svelte';
  import { i18n, t } from '$lib/i18n/index.svelte';
  import { accountName, formatDay, formatMoney, isoDate, ledger, monthLabel } from '$lib/ledger.svelte';
  import type { Goal, GoalEntry, GoalKind, Goals } from '$lib/types';
  import { goalKindName, goalLine, goalStatusIcon, goalStatusName } from '$lib/wealth';
  import Icon from '$lib/components/Icon.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import EntryDialog from '$lib/components/wealth/EntryDialog.svelte';
  import GoalDialog from '$lib/components/wealth/GoalDialog.svelte';

  let data = $state<Goals | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let expanded = $state<Record<string, boolean>>({});
  let showDone = $state(false);

  let goalOpen = $state(false);
  let currentGoal = $state<Goal | null>(null);
  let preset = $state<{ kind: GoalKind; name: string; target: number | null } | null>(null);

  let entryOpen = $state(false);
  let entryGoal = $state<Goal | null>(null);
  let currentEntry = $state<GoalEntry | null>(null);
  let direction = $state<'in' | 'out'>('in');

  async function load() {
    try {
      data = await api.goals();
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }

  $effect(() => {
    load();
  });

  function editGoal(g: Goal | null, p: typeof preset = null) {
    currentGoal = g;
    preset = p;
    goalOpen = true;
  }

  function editEntry(g: Goal, e: GoalEntry | null, d: 'in' | 'out' = 'in') {
    entryGoal = g;
    currentEntry = e;
    direction = d;
    entryOpen = true;
  }

  /** Was diesen Monat noch zur Sparrate fehlt (höchstens bis zum Ziel). */
  function rateLeft(g: Goal): number {
    if (!g.monthly || g.doneAt || g.status === 'reached') return 0;
    const left = g.monthly - Math.max(0, g.thisMonth);
    return Math.max(0, g.remaining !== null ? Math.min(left, g.remaining) : left);
  }

  async function payRate(g: Goal) {
    busy = true;
    try {
      await api.saveGoalEntry({ goalId: g.id, date: isoDate(new Date()), amount: rateLeft(g), note: t('goals.rateNote') });
      await load();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const goals = $derived(data?.goals ?? []);
  const active = $derived(goals.filter((g) => !g.doneAt));
  const finished = $derived(goals.filter((g) => g.doneAt));
  const emergency = $derived(active.find((g) => g.kind === 'emergency') ?? null);
  const empty = $derived(data !== null && !goals.length);
  const monthName = $derived(new Intl.DateTimeFormat(i18n.locale, { month: 'long' }).format(new Date()));
  const overAllocated = $derived((data?.accounts ?? []).filter((a) => a.free < 0));
</script>

<header class="head">
  <div>
    <h1>{t('goals.title')}</h1>
    <p class="muted">{t('goals.lead')}</p>
  </div>
  <div class="actions">
    <button class="btn primary" onclick={() => editGoal(null)}><Icon name="plus" size={16} />{t('goals.add')}</button>
  </div>
</header>

{#if error}<p class="notice error" role="alert">{error}</p>{/if}

{#if data && active.length}
  <div class="stats">
    <div class="stat">
      <span class="label">{t('goals.stat.saved')}</span>
      <strong>{formatMoney(data.saved)}</strong>
      <span class="muted">{t('goals.stat.saved.sub', { count: active.length })}</span>
    </div>
    <div class="stat">
      <span class="label">{t('goals.stat.monthly')}</span>
      <strong>{formatMoney(data.monthly)}</strong>
      <span class="muted">{t('goals.stat.monthly.sub')}</span>
    </div>
    <div class="stat">
      <span class="label">{t('goals.stat.thisMonth')}</span>
      <strong>{formatMoney(data.thisMonth, 'EUR', data.thisMonth !== 0)}</strong>
      <span class="muted">{monthLabel(isoDate(new Date()).slice(0, 7))}</span>
    </div>
    <div class="stat">
      <span class="label with-info">
        {t('goals.stat.emergency')}
        <InfoTip topic={t('goals.stat.emergency')} text={t('goals.emergency.info')} />
      </span>
      {#if emergency}
        <strong>{emergency.percent !== null ? `${Math.min(emergency.percent, 999)} %` : formatMoney(emergency.saved)}</strong>
        <span class="muted">{emergency.targetAmount ? t('goals.ofAmount', { amount: formatMoney(emergency.targetAmount) }) : formatMoney(emergency.saved)}</span>
      {:else}
        <strong class="none">{t('goals.stat.emergency.none')}</strong>
        <span class="muted">{data.emergency.suggested ? t('goals.stat.emergency.suggested', { amount: formatMoney(data.emergency.suggested) }) : '–'}</span>
      {/if}
    </div>
  </div>
{/if}

{#if data && !emergency && !empty}
  <section class="tip-card">
    <span class="tip-icon"><Icon name="shield" size={20} /></span>
    <div>
      <strong>{t('goals.emergency.title')}</strong>
      <p class="muted">
        {data.emergency.suggested
          ? t('goals.emergency.text', { amount: formatMoney(data.emergency.suggested), expense: formatMoney(data.emergency.monthlyExpense) })
          : t('goals.emergency.textNoData')}
      </p>
    </div>
    <button class="btn small" onclick={() => editGoal(null, { kind: 'emergency', name: t('goals.kind.emergency'), target: data?.emergency.suggested || null })}>
      {t('goals.emergency.create')}
    </button>
  </section>
{/if}

{#if active.length}
  <ul class="goals">
    {#each active as g (g.id)}
      {@render card(g)}
    {/each}
  </ul>
{/if}

{#if finished.length}
  <button class="link-btn done-toggle" onclick={() => (showDone = !showDone)} aria-expanded={showDone}>
    {showDone ? t('goals.done.hide') : t('goals.done.show', { count: finished.length })}
  </button>
  {#if showDone}
    <ul class="goals done">
      {#each finished as g (g.id)}
        {@render card(g)}
      {/each}
    </ul>
  {/if}
{/if}

{#if data?.accounts.length}
  <section class="block">
    <div class="block-head">
      <h2 class="with-info">
        {t('goals.accounts.title')}
        <InfoTip topic={t('goals.accounts.title')} text={t('goals.accounts.info')} />
      </h2>
    </div>
    <table class="shares">
      <thead>
        <tr>
          <th scope="col">{t('goals.accounts.account')}</th>
          <th scope="col" class="num">{t('goals.accounts.balance')}</th>
          <th scope="col" class="num">{t('goals.accounts.allocated')}</th>
          <th scope="col" class="num">{t('goals.accounts.free')}</th>
        </tr>
      </thead>
      <tbody>
        {#each data.accounts as a (a.accountId)}
          <tr>
            <th scope="row">{a.name}</th>
            <td class="num">{formatMoney(a.balance)}</td>
            <td class="num">{formatMoney(a.allocated)}</td>
            <td class="num" class:negative={a.free < 0}>
              {#if a.free < 0}<Icon name="alert" size={14} />{/if}
              {formatMoney(a.free)}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if overAllocated.length}
      <p class="warn-line"><Icon name="alert" size={15} />{t('goals.accounts.over', { name: overAllocated[0].name, amount: formatMoney(-overAllocated[0].free) })}</p>
    {/if}
  </section>
{/if}

{#if empty}
  <section class="empty">
    <span class="big-icon"><Icon name="target" size={26} /></span>
    <h2>{t('goals.empty.title')}</h2>
    <p class="muted">{t('goals.empty.text')}</p>
    <div class="actions">
      <button class="btn primary" onclick={() => editGoal(null)}><Icon name="plus" size={16} />{t('goals.add')}</button>
      <button class="btn" onclick={() => editGoal(null, { kind: 'emergency', name: t('goals.kind.emergency'), target: data?.emergency.suggested || null })}>
        <Icon name="shield" size={16} />{t('goals.emergency.create')}
      </button>
    </div>
    {#if data?.emergency.suggested}
      <p class="muted small">{t('goals.emergency.text', { amount: formatMoney(data.emergency.suggested), expense: formatMoney(data.emergency.monthlyExpense) })}</p>
    {/if}
  </section>
{/if}

{#if data}
  <p class="foot muted"><Icon name="info" size={15} />{t('goals.foot')}</p>
{/if}

{#snippet card(g: Goal)}
  {@const left = rateLeft(g)}
  <li class="goal {g.status}">
    <div class="top">
      <button class="title" onclick={() => editGoal(g)} aria-label={t('goals.editNamed', { name: g.name })}>
        <strong>{g.name}</strong>
        {#if g.name !== goalKindName(g.kind)}<span class="kind">{goalKindName(g.kind)}</span>{/if}
      </button>
      <span class="status {g.status}">
        <Icon name={goalStatusIcon[g.status]} size={14} />
        {goalStatusName(g.status)}
      </span>
    </div>

    <div class="figure">
      <strong>{formatMoney(g.saved)}</strong>
      {#if g.targetAmount}<span class="muted">{t('goals.ofAmount', { amount: formatMoney(g.targetAmount) })}</span>{/if}
      {#if g.percent !== null}<span class="percent">{Math.min(g.percent, 999)} %</span>{/if}
    </div>

    {#if g.targetAmount}
      <div
        class="track {g.status}"
        role="progressbar"
        aria-label={t('goals.progress', { name: g.name })}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.min(100, g.percent ?? 0)}
      >
        <span class="fill" style:width={`${Math.min(100, g.percent ?? 0)}%`}></span>
      </div>
    {/if}

    <p class="line">{goalLine(g)}</p>
    <p class="meta muted">
      {#if g.targetDate}<span>{t('goals.until', { date: formatDay(g.targetDate) })}</span>{/if}
      <!-- Die Sparrate steht schon im Satz darüber, außer wenn es zu knapp ist -->
      {#if g.monthly && (g.status === 'behind' || g.status === 'reached')}<span>{t('goals.rate', { amount: formatMoney(g.monthly) })}</span>{/if}
      {#if g.accountId}<span>{t('goals.on', { account: accountName(g.accountId) })}</span>{/if}
      {#if g.thisMonth !== 0}<span>{t('goals.thisMonth', { amount: formatMoney(g.thisMonth, 'EUR', true) })}</span>{/if}
    </p>

    {#if left > 0}
      <div class="due">
        <span>{t('goals.due', { month: monthName })}</span>
        <button class="btn small primary" disabled={busy} onclick={() => payRate(g)}>
          <Icon name="check" size={15} />{t('goals.payRate', { amount: formatMoney(left) })}
        </button>
      </div>
    {/if}

    {#if !g.doneAt}
      <div class="buttons">
        <button class="btn small" onclick={() => editEntry(g, null, 'in')}><Icon name="plus" size={15} />{t('goals.deposit')}</button>
        <button class="btn small" disabled={g.saved <= 0} onclick={() => editEntry(g, null, 'out')}><Icon name="minus" size={15} />{t('goals.withdraw')}</button>
        {#if g.entries.length}
          <button class="link-btn history-toggle" aria-expanded={!!expanded[g.id]} onclick={() => (expanded[g.id] = !expanded[g.id])}>
            {expanded[g.id] ? t('goals.history.hide') : t('goals.history.show', { count: g.entries.length })}
          </button>
        {/if}
      </div>
    {:else if g.entries.length}
      <button class="link-btn history-toggle" aria-expanded={!!expanded[g.id]} onclick={() => (expanded[g.id] = !expanded[g.id])}>
        {expanded[g.id] ? t('goals.history.hide') : t('goals.history.show', { count: g.entries.length })}
      </button>
    {/if}

    {#if expanded[g.id]}
      <ul class="history">
        {#each g.entries as e (e.id)}
          <li>
            <button class="entry" onclick={() => editEntry(g, e)}>
              <span class="when">{formatDay(e.date)}</span>
              <span class="what muted">{e.note ?? (e.amount < 0 ? t('goals.entry.out') : t('goals.entry.in'))}</span>
              <span class="amount" class:out={e.amount < 0}>{formatMoney(e.amount, 'EUR', true)}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<GoalDialog bind:open={goalOpen} goal={currentGoal} {preset} suggested={data?.emergency.suggested ?? 0} onsaved={load} />
<EntryDialog bind:open={entryOpen} goal={entryGoal} entry={currentEntry} {direction} onsaved={load} />

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    margin-bottom: 24px;
  }

  .head p {
    margin-top: 6px;
    max-width: 62ch;
  }

  .actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 20px;
  }

  .stat {
    display: grid;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .stat .label {
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-2);
  }

  .stat .with-info {
    height: 18px;
  }

  .stat strong {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }

  .stat strong.none {
    color: var(--ink-2);
    font-size: var(--text-l);
  }

  .stat .muted {
    font-size: var(--text-xs);
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .tip-card {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 14px;
    margin-bottom: 20px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .tip-card p {
    margin-top: 2px;
    font-size: var(--text-s);
  }

  .tip-icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .goals {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(330px, 1fr));
    gap: 14px;
    margin: 0 0 22px;
    padding: 0;
    list-style: none;
  }

  .goal {
    display: grid;
    align-content: start;
    gap: 8px;
    padding: 16px 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .goals.done .goal {
    background: var(--surface-2);
  }

  .top {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
  }

  .title {
    display: grid;
    gap: 1px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .title strong {
    font-size: var(--text-m);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title:hover strong {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .kind {
    font-size: var(--text-xs);
    color: var(--ink-2);
  }

  .status {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--ink-2);
  }

  .status.on_track,
  .status.reached {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 12%, var(--surface));
  }

  .status.behind {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 14%, var(--surface));
  }

  .figure {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-variant-numeric: tabular-nums;
  }

  .figure strong {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  .figure .muted {
    font-size: var(--text-s);
  }

  .percent {
    margin-left: auto;
    font-size: var(--text-s);
    font-weight: 600;
    color: var(--ink-2);
  }

  /* Fortschritt: Spur ist eine hellere Stufe derselben Farbe. */
  .track {
    --tone: var(--chart-1);
    height: 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--tone) 16%, var(--surface));
  }

  .track.on_track,
  .track.reached {
    --tone: var(--ok);
  }

  .track.behind {
    --tone: var(--warn);
  }

  .track.done {
    --tone: var(--ink-3);
  }

  .fill {
    display: block;
    height: 100%;
    min-width: 4px;
    border-radius: inherit;
    background: var(--tone);
  }

  .line {
    font-size: var(--text-s);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    font-size: var(--text-xs);
  }

  .due {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 8px 8px 12px;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: var(--text-s);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
  }

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: var(--text-s);
    cursor: pointer;
  }

  .history-toggle {
    justify-self: start;
    margin-left: auto;
  }

  .history {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line);
  }

  .entry {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 10px;
    width: 100%;
    padding: 7px 2px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--text-s);
    text-align: left;
    cursor: pointer;
  }

  .entry:hover {
    background: var(--surface-2);
  }

  .entry .when {
    font-variant-numeric: tabular-nums;
  }

  .entry .what {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .entry .amount {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ok);
  }

  .entry .amount.out {
    color: var(--ink);
  }

  .done-toggle {
    display: block;
    margin: -8px 0 18px;
  }

  .block {
    margin-bottom: 22px;
    padding: 16px 18px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
  }

  .block-head {
    margin-bottom: 8px;
  }

  .block-head h2 {
    font-size: var(--text-m);
  }

  .shares {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
  }

  .shares th,
  .shares td {
    padding: 8px 4px;
    border-top: 1px solid var(--line);
    text-align: left;
  }

  .shares thead th {
    border-top: 0;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--ink-2);
  }

  .shares tbody th {
    font-weight: 560;
  }

  .num {
    text-align: right !important;
    font-variant-numeric: tabular-nums;
  }

  td.negative {
    color: var(--danger);
    font-weight: 600;
  }

  td.negative :global(svg) {
    vertical-align: -2px;
    margin-right: 4px;
  }

  .warn-line {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
    font-size: var(--text-s);
    color: var(--danger);
  }

  .empty {
    display: grid;
    justify-items: center;
    gap: 10px;
    padding: 48px 24px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
    text-align: center;
  }

  .empty p {
    max-width: 56ch;
  }

  .big-icon {
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .small {
    font-size: var(--text-s);
  }

  .foot {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 8px;
    font-size: var(--text-s);
  }

  .foot :global(svg) {
    flex: none;
    margin-top: 2px;
  }

  @media (max-width: 900px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
