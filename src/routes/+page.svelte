<script lang="ts">
  import { app, errorText, methodName } from '$lib/app.svelte';
  import { api } from '$lib/api';
  import { t } from '$lib/i18n/index.svelte';
  import { categoryColor, categoryName, currentMonth, dayHeading, formatDay, formatMoney, ledger, monthLabel, monthRange } from '$lib/ledger.svelte';
  import type { Alert, CommitmentsSummary, ForecastMonth, Overview, Transaction } from '$lib/types';
  import Icon from '$lib/components/Icon.svelte';
  import CategoryPill from '$lib/components/ledger/CategoryPill.svelte';
  import Money from '$lib/components/ledger/Money.svelte';
  import TransactionDialog from '$lib/components/ledger/TransactionDialog.svelte';
  import AiDialog from '$lib/components/ai/AiDialog.svelte';
  import { aiReady } from '$lib/ai.svelte';
  import { alertHref, alertIcon, alertText, alertTitle } from '$lib/planning.svelte';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import PluginView from '$lib/components/plugin/PluginView.svelte';
  import { activePlugins, local, pluginHref } from '$lib/extensions.svelte';

  // Widgets der eingeschalteten Plugins (z. B. offene Beträge aus „Verleihen“).
  const widgets = $derived(activePlugins().flatMap((p) => p.widgets.map((w) => ({ plugin: p, view: w }))));

  const hour = new Date().getHours();
  const greeting = hour < 11 ? 'overview.greeting.morning' : hour < 18 ? 'overview.greeting.day' : 'overview.greeting.evening';

  const protections = $derived([
    t('overview.status.encrypted'),
    t('overview.status.auth', { method: methodName() }),
    app.status?.config.autoUpdate ? t('overview.status.updatesOn') : t('overview.status.updatesOff'),
    t('overview.status.logbook')
  ]);

  let offset = $state(0);
  let data = $state<Overview | null>(null);
  let commitments = $state<CommitmentsSummary | null>(null);
  let error = $state<string | null>(null);
  let dialogOpen = $state(false);
  let aiOpen = $state(false);
  let current = $state<Transaction | null>(null);

  const month = $derived(currentMonth(offset));
  const range = $derived(monthRange(month));
  const hasAccounts = $derived(ledger.accounts.length > 0);
  const active = $derived(ledger.accounts.filter((a) => !a.archived));

  async function load() {
    try {
      data = await api.overview(month);
      error = null;
    } catch (err) {
      error = errorText(err);
    }
  }

  $effect(() => {
    month;
    if (hasAccounts) load();
  });

  // Verträge und Raten hängen nicht am gewählten Monat.
  async function loadCommitments() {
    try {
      commitments = await api.commitments();
    } catch {
      commitments = null;
    }
  }

  $effect(() => {
    if (hasAccounts) loadCommitments();
  });

  // Hinweise und Prognose gelten immer ab heute.
  let alerts = $state<Alert[]>([]);
  let monthEnd = $state<ForecastMonth | null>(null);
  let showAllAlerts = $state(false);

  async function loadWatch() {
    try {
      const [list, forecast] = await Promise.all([api.alerts(), api.forecast(1)]);
      alerts = list;
      monthEnd = forecast.months[0] ?? null;
    } catch {
      alerts = [];
      monthEnd = null;
    }
  }

  $effect(() => {
    if (hasAccounts) loadWatch();
  });

  async function dismissAlert(a: Alert) {
    alerts = alerts.filter((x) => x.key !== a.key);
    try {
      await api.dismissAlert(a.key);
    } catch {
      loadWatch();
    }
  }

  async function resetAlerts() {
    await api.resetAlerts().catch(() => 0);
    loadWatch();
  }

  const visibleAlerts = $derived(showAllAlerts ? alerts : alerts.slice(0, 4));

  const hasCommitments = $derived(!!commitments && (commitments.contracts > 0 || commitments.openPlans > 0));

  /** Veränderung zum Vormonat in Prozent, `null` ohne Vergleichswert. */
  function change(now: number, before: number): number | null {
    if (!before) return null;
    return Math.round(((Math.abs(now) - Math.abs(before)) / Math.abs(before)) * 100);
  }

  const net = $derived(data ? data.month.income + data.month.expense : 0);
  const maxCategory = $derived(data ? Math.max(1, ...data.topCategories.map((c) => Math.abs(c.amount))) : 1);
  const monthTx = (extra = '') => `/umsaetze?von=${range.from}&bis=${range.to}${extra}`;

  function refresh() {
    load();
    loadCommitments();
    loadWatch();
  }

  function open(tx: Transaction) {
    current = tx;
    dialogOpen = true;
  }
</script>

<h1>{t(greeting)}</h1>

{#if !hasAccounts}
  <section class="ledger" aria-labelledby="empty-title">
    <div class="lines" aria-hidden="true">
      {#each Array(5) as _}<span></span>{/each}
    </div>
    <div class="empty">
      <h2 id="empty-title">{t('overview.empty.title')}</h2>
      <p>{t('overview.empty.text')}</p>
      <div class="cta">
        <a class="btn primary" href="/import"><Icon name="upload" size={16} />{t('overview.empty.import')}</a>
        <a class="btn" href="/konten?neu=1"><Icon name="plus" size={16} />{t('overview.empty.account')}</a>
      </div>
    </div>
  </section>
{:else}
  <div class="month-nav">
    <button class="icon-btn" aria-label={t('overview.prevMonth')} onclick={() => offset--}>
      <span class="flip"><Icon name="arrow" size={16} /></span>
    </button>
    <h2>{monthLabel(month)}</h2>
    <button class="icon-btn" aria-label={t('overview.nextMonth')} disabled={offset >= 0} onclick={() => offset++}>
      <Icon name="arrow" size={16} />
    </button>
    {#if offset !== 0}<button class="link-btn" onclick={() => (offset = 0)}>{t('overview.thisMonth')}</button>{/if}
  </div>

  {#if error}<p class="notice" role="alert"><Icon name="alert" size={16} />{error}</p>{/if}

  <div class="kpis">
    <a class="kpi" href="/konten">
      <span class="label">{t('overview.kpi.balance')}</span>
      <span class="value"><Money cents={data?.totalBalance ?? 0} sign={false} /></span>
      <span class="sub">{t('overview.kpi.accounts', { count: data?.accountCount ?? active.length })}</span>
    </a>
    <a class="kpi" href={monthTx('&richtung=in')}>
      <span class="label">{t('overview.kpi.income')}</span>
      <span class="value pos">{formatMoney(data?.month.income ?? 0)}</span>
      {@render delta(change(data?.month.income ?? 0, data?.previousMonth.income ?? 0), true)}
    </a>
    <a class="kpi" href={monthTx('&richtung=out')}>
      <span class="label">{t('overview.kpi.expense')}</span>
      <span class="value">{formatMoney(Math.abs(data?.month.expense ?? 0))}</span>
      {@render delta(change(data?.month.expense ?? 0, data?.previousMonth.expense ?? 0), false)}
    </a>
    <a class="kpi" href={monthTx()}>
      <span class="label">{t('overview.kpi.net')}</span>
      <span class="value" class:pos={net > 0} class:neg={net < 0}>{formatMoney(net, 'EUR', true)}</span>
      <span class="sub">{net >= 0 ? t('overview.kpi.saved') : t('overview.kpi.overspent')}</span>
    </a>
  </div>

  {#if data && data.uncategorized > 0}
    <div class="uncat">
      <Icon name="tag" size={16} />
      <span>{t('overview.uncategorized', { count: data.uncategorized })}</span>
      <span class="right">
        {#if aiReady()}
          <button class="ai" onclick={() => (aiOpen = true)}><Icon name="wand" size={14} />{t('ai.action')}</button>
        {/if}
        <a class="go" href="/umsaetze?kategorie=none&zeitraum=all">{t('overview.uncategorized.action')} <Icon name="arrow" size={14} /></a>
      </span>
    </div>
  {/if}

  {#if commitments && commitments.suggestions > 0 && !hasCommitments}
    <div class="uncat hint">
      <Icon name="calendar" size={16} />
      <span>{t('overview.commitments.suggestions', { count: commitments.suggestions })}</span>
      <span class="right">
        <a class="go" href="/vertraege">{t('overview.commitments.review')} <Icon name="arrow" size={14} /></a>
      </span>
    </div>
  {/if}

  {#if offset === 0}
    <section class="watch" aria-labelledby="watch-title">
      <div class="sec-head">
        <h2 id="watch-title" class="with-info">{t('alerts.title')}<InfoTip topic={t('alerts.title')} text={t('alerts.info')} /></h2>
        {#if monthEnd}
          <a href="/prognose" class="teaser">
            {t('overview.forecast', { month: monthLabel(monthEnd.month), amount: formatMoney(monthEnd.balance) })}
            <Icon name="arrow" size={14} />
          </a>
        {/if}
      </div>
      {#if alerts.length}
        <ul class="watch-list">
          {#each visibleAlerts as a (a.key)}
            <li class={a.level}>
              <span class="badge-icon" title={t(`alerts.level.${a.level}`)}>
                <Icon name={alertIcon[a.kind]} size={16} />
                <span class="visually-hidden">{t(`alerts.level.${a.level}`)}:</span>
              </span>
              <a href={alertHref(a)}>
                <strong>{alertTitle(a)}</strong>
                <span class="muted">{alertText(a)}</span>
              </a>
              <button class="dismiss" aria-label={t('alerts.dismiss')} title={t('alerts.dismiss')} onclick={() => dismissAlert(a)}>
                <Icon name="x" size={15} />
              </button>
            </li>
          {/each}
        </ul>
        {#if alerts.length > 4}
          <button class="link-btn more" onclick={() => (showAllAlerts = !showAllAlerts)}>
            {showAllAlerts ? t('alerts.less') : t('alerts.more', { count: alerts.length - 4 })}
          </button>
        {/if}
      {:else}
        <p class="muted quiet">{t('alerts.none')}</p>
      {/if}
      <button class="link-btn more reset" onclick={resetAlerts}>{t('alerts.reset')}</button>
    </section>
  {/if}

  <div class="columns">
    <section>
      <div class="sec-head">
        <h2>{t('overview.categories.title')}</h2>
        <a href="/kategorien">{t('overview.categories.manage')}</a>
      </div>
      {#if data?.topCategories.length}
        <ul class="bars">
          {#each data.topCategories as c (c.categoryId ?? 'none')}
            <li>
              <a href={monthTx(`&kategorie=${c.categoryId ?? 'none'}`)}>
                <span class="bar-label">
                  <span class="dot" style:background={categoryColor(c.categoryId)}></span>
                  {c.categoryId ? categoryName(c.categoryId) : t('category.none')}
                </span>
                <span class="bar-amount">{formatMoney(Math.abs(c.amount))}</span>
                <span class="track">
                  <span
                    class="fill"
                    style:width={`${Math.max(2, (Math.abs(c.amount) / maxCategory) * 100)}%`}
                    style:background={c.categoryId ? categoryColor(c.categoryId) : 'var(--line-strong)'}
                  ></span>
                </span>
              </a>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted quiet">{t('overview.categories.empty')}</p>
      {/if}
    </section>

    <section>
      <div class="sec-head">
        <h2>{t('overview.recent.title')}</h2>
        <a href="/umsaetze?zeitraum=all">{t('overview.recent.all')}</a>
      </div>
      {#if data?.recent.length}
        <ul class="recent">
          {#each data.recent as tx (tx.id)}
            <li>
              <button onclick={() => open(tx)}>
                <span class="when muted">{dayHeading(tx.bookingDate)}</span>
                <span class="who">{tx.counterparty || tx.purpose || t('tx.unknown')}</span>
                <span class="cat"><CategoryPill id={tx.categoryId} /></span>
                <Money cents={tx.amount} currency={tx.currency} />
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted quiet">{t('overview.recent.empty')}</p>
      {/if}
    </section>
  </div>

  {#if commitments && hasCommitments}
    <div class="columns">
      <section>
        <div class="sec-head">
          <h2>{t('overview.upcoming.title')}</h2>
          <a href="/vertraege">{t('overview.upcoming.all')}</a>
        </div>
        {#if commitments.upcoming.length}
          <ul class="recent upcoming">
            {#each commitments.upcoming.slice(0, 6) as u (u.source + u.id + u.date)}
              <li>
                <a href="/vertraege">
                  <span class="when muted">{dayHeading(u.date)}</span>
                  <span class="who">{u.name}</span>
                  <span class="cat muted">{u.source === 'plan' ? t('overview.upcoming.plan') : ''}</span>
                  <Money cents={u.amount} />
                </a>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted quiet">{t('overview.upcoming.empty')}</p>
        {/if}
      </section>
      <section>
        <div class="sec-head">
          <h2>{t('overview.commitments.title')}</h2>
        </div>
        <dl class="figures">
          <div>
            <dt>{t('overview.commitments.fixed')}</dt>
            <dd>{formatMoney(Math.abs(commitments.fixedMonthly))}</dd>
          </div>
          <div>
            <dt>{t('overview.commitments.plans')}</dt>
            <dd>{formatMoney(Math.abs(commitments.plansMonthly))}</dd>
          </div>
          <div>
            <dt>{t('overview.commitments.debt')}</dt>
            <dd>{formatMoney(commitments.debt)}</dd>
          </div>
        </dl>
        {#if commitments.suggestions}
          <ul class="alerts">
            <li>
              <Icon name="calendar" size={15} />
              <a href="/vertraege">{t('overview.commitments.suggestions', { count: commitments.suggestions })}</a>
            </li>
          </ul>
        {/if}
      </section>
    </div>
  {/if}
{/if}

{#if widgets.length}
  <div class="columns widgets">
    {#each widgets as w (w.plugin.id + w.view.id)}
      <section aria-label={local(w.view.title)}>
        <div class="sec-head">
          <h2>{local(w.view.title)}</h2>
          {#if w.plugin.pages.length}
            <a href={pluginHref(w.plugin.id, w.plugin.pages[0].id)}>{t('overview.widget.open')}</a>
          {/if}
        </div>
        <PluginView plugin={w.plugin} target={`widget:${w.view.id}`} compact />
      </section>
    {/each}
  </div>
{/if}

<div class="columns status">
  <section>
    <h2>{t('overview.status.title')}</h2>
    <ul class="checks">
      {#each protections as line}
        <li><span class="tick"><Icon name="check" size={14} /></span>{line}</li>
      {/each}
    </ul>
  </section>
  <section>
    <h2>{t('overview.next.title')}</h2>
    <ul class="next">
      {#each [1, 2, 3, 4] as n}
        <li>{t(`overview.next.${n}`)}</li>
      {/each}
    </ul>
  </section>
</div>

{#snippet delta(pct: number | null, upIsGood: boolean)}
  {#if pct === null}
    <span class="sub">{t('overview.kpi.noCompare')}</span>
  {:else}
    <span class="sub" class:good={pct !== 0 && pct > 0 === upIsGood} class:bad={pct !== 0 && pct > 0 !== upIsGood}>
      {t('overview.kpi.vsLast', { change: `${pct > 0 ? '+' : ''}${pct} %` })}
    </span>
  {/if}
{/snippet}

<TransactionDialog bind:open={dialogOpen} tx={current} onchanged={refresh} />
<AiDialog bind:open={aiOpen} onapplied={refresh} />

<style>
  h1 {
    margin-bottom: 22px;
  }

  /* Leere Kontoauszugs-Zeilen als Platzhalter für kommende Umsätze. */
  .ledger {
    position: relative;
    border-radius: var(--radius-l);
    border: 1px solid var(--line);
    background: var(--surface);
    overflow: hidden;
  }

  .lines {
    display: grid;
  }

  .lines span {
    height: 52px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(
      to right,
      transparent 0 120px,
      var(--line) 120px 121px,
      transparent 121px calc(100% - 140px),
      var(--line) calc(100% - 140px) calc(100% - 139px),
      transparent calc(100% - 139px)
    );
  }

  .lines span:last-child {
    border-bottom: 0;
  }

  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    align-content: center;
    justify-items: start;
    gap: 8px;
    padding: 0 36px;
    background: linear-gradient(to right, var(--surface) 0 55%, color-mix(in srgb, var(--surface) 60%, transparent));
  }

  .empty p {
    max-width: 52ch;
    color: var(--ink-2);
  }

  .cta {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  a.btn {
    text-decoration: none;
  }

  .month-nav {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 14px;
  }

  .month-nav h2 {
    min-width: 11ch;
    font-size: var(--text-l);
    text-align: center;
  }

  .month-nav .link-btn {
    margin-left: 10px;
    font-size: var(--text-s);
  }

  .flip {
    display: grid;
    transform: scaleX(-1);
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface);
    color: var(--ink-2);
    cursor: pointer;
  }

  .icon-btn:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--line-strong);
  }

  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .notice {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 10px 14px;
    margin-bottom: 14px;
    border-radius: var(--radius-m);
    background: var(--danger-soft);
    color: var(--danger);
  }

  .kpis {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }

  .kpi {
    display: grid;
    gap: 4px;
    padding: 16px 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface);
    color: inherit;
    text-decoration: none;
    transition: border-color 0.15s;
  }

  .kpi:hover {
    border-color: var(--line-strong);
  }

  .kpi .label {
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-3);
  }

  .kpi .value {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }

  .value.pos {
    color: var(--ok);
  }

  .value.neg {
    color: var(--danger);
  }

  .sub {
    font-size: var(--text-xs);
    color: var(--ink-3);
  }

  .sub.good {
    color: var(--ok);
  }

  .sub.bad {
    color: var(--danger);
  }

  .uncat {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
    padding: 11px 16px;
    border-radius: var(--radius-m);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--text-s);
    text-decoration: none;
  }

  .uncat.hint {
    background: var(--accent-soft);
    color: var(--accent-strong);
  }

  .uncat .right {
    display: inline-flex;
    align-items: center;
    gap: 16px;
    margin-left: auto;
  }

  .uncat .go,
  .uncat .ai {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: inherit;
    font-weight: 600;
    text-decoration: none;
  }

  .uncat .ai {
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid currentColor;
    border-radius: var(--radius-s);
    background: none;
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .uncat .ai:hover {
    background: rgb(255 255 255 / 35%);
  }

  .columns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 40px;
    margin-top: 32px;
  }

  .columns.status {
    margin-top: 44px;
  }

  .columns.widgets section {
    min-width: 0;
  }

  .columns h2,
  .watch h2 {
    margin-bottom: 14px;
    font-size: var(--text-m);
  }

  .sec-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .sec-head a {
    font-size: var(--text-s);
    text-decoration: none;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .bars li + li {
    margin-top: 12px;
  }

  .bars a {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px 12px;
    color: inherit;
    text-decoration: none;
  }

  .bar-label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--text-s);
  }

  .bar-amount {
    font-size: var(--text-s);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .dot {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }

  .track {
    grid-column: 1 / -1;
    height: 8px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    transition: width 0.3s var(--ease);
  }

  .bars a:hover .bar-label {
    color: var(--accent);
  }

  .recent li + li {
    border-top: 1px solid var(--line);
  }

  .recent button {
    display: grid;
    grid-template-columns: 1fr auto;
    grid-template-areas: 'who amount' 'when cat';
    gap: 2px 12px;
    width: 100%;
    padding: 9px 4px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .recent button:hover {
    background: var(--surface-2);
  }

  .recent .who {
    grid-area: who;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 560;
  }

  .recent .when {
    grid-area: when;
    font-size: var(--text-xs);
  }

  .recent .cat {
    grid-area: cat;
    justify-self: end;
    max-width: 180px;
  }

  .recent :global(.money) {
    grid-area: amount;
  }

  .upcoming a {
    display: grid;
    grid-template-columns: 1fr auto;
    grid-template-areas: 'who amount' 'when cat';
    gap: 2px 12px;
    padding: 9px 4px;
    color: inherit;
    text-decoration: none;
  }

  .upcoming a:hover {
    background: var(--surface-2);
  }

  .upcoming .cat {
    font-size: var(--text-xs);
  }

  .figures {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
    margin: 0;
    padding: 12px 0 14px;
    border-top: 1px solid var(--line);
  }

  .figures dt {
    color: var(--ink-3);
    font-size: var(--text-xs);
  }

  .figures dd {
    margin: 2px 0 0;
    font-size: var(--text-l);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .alerts li {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 9px 0;
    border-top: 1px solid var(--line);
    color: var(--ink-2);
    font-size: var(--text-s);
  }

  .alerts a {
    color: inherit;
    text-decoration: none;
  }

  .alerts a:hover {
    text-decoration: underline;
  }

  .watch {
    margin-top: 32px;
  }

  .with-info {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .teaser {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .watch-list li {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) 32px;
    align-items: center;
    gap: 12px;
    padding: 9px 0;
    border-top: 1px solid var(--line);
  }

  .badge-icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--surface-2);
    color: var(--ink-2);
  }

  .watch-list li.danger .badge-icon {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .watch-list li.warn .badge-icon {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .watch-list a {
    display: grid;
    gap: 1px;
    min-width: 0;
    color: inherit;
    text-decoration: none;
  }

  .watch-list a strong {
    font-weight: 600;
  }

  .watch-list a .muted {
    font-size: var(--text-s);
  }

  .watch-list a:hover strong {
    color: var(--accent);
  }

  .dismiss {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: var(--ink-3);
    cursor: pointer;
  }

  .dismiss:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .more {
    margin-top: 6px;
    font-size: var(--text-s);
  }

  .more.reset {
    display: block;
    color: var(--ink-3);
  }

  .quiet {
    padding: 14px 0;
    border-top: 1px solid var(--line);
    font-size: var(--text-s);
  }

  .checks li,
  .next li {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 9px 0;
    border-top: 1px solid var(--line);
    color: var(--ink-2);
  }

  .tick {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    margin-top: 1px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--ok) 14%, transparent);
    color: var(--ok);
  }

  .next li::before {
    content: '';
    flex: none;
    width: 7px;
    height: 7px;
    margin: 8px 6px 0 6px;
    border-radius: 50%;
    border: 1.5px solid var(--ink-3);
  }

  @media (max-width: 1100px) {
    .kpis {
      grid-template-columns: repeat(2, 1fr);
    }
  }

  @media (max-width: 1000px) {
    .columns {
      grid-template-columns: 1fr;
    }
  }
</style>
