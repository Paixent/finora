<script lang="ts">
  import { app, methodName } from '$lib/app.svelte';
  import { t } from '$lib/i18n/index.svelte';
  import Icon from '$lib/components/Icon.svelte';

  const hour = new Date().getHours();
  const greeting = hour < 11 ? 'overview.greeting.morning' : hour < 18 ? 'overview.greeting.day' : 'overview.greeting.evening';

  const protections = $derived([
    t('overview.status.encrypted'),
    t('overview.status.auth', { method: methodName() }),
    app.status?.config.autoUpdate ? t('overview.status.updatesOn') : t('overview.status.updatesOff'),
    t('overview.status.logbook')
  ]);
</script>

<h1>{t(greeting)}</h1>

<section class="ledger" aria-labelledby="empty-title">
  <div class="lines" aria-hidden="true">
    {#each Array(5) as _}<span></span>{/each}
  </div>
  <div class="empty">
    <h2 id="empty-title">{t('overview.empty.title')}</h2>
    <p>{t('overview.empty.text')}</p>
  </div>
</section>

<div class="columns">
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

<style>
  h1 {
    margin-bottom: 28px;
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
    height: 44px;
    border-bottom: 1px solid var(--line);
    background:
      linear-gradient(to right, transparent 0 120px, var(--line) 120px 121px, transparent 121px calc(100% - 140px), var(--line) calc(100% - 140px) calc(100% - 139px), transparent calc(100% - 139px));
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

  .columns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 40px;
    margin-top: 40px;
  }

  .columns h2 {
    margin-bottom: 14px;
    font-size: var(--text-m);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  li {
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

  @media (max-width: 1000px) {
    .columns {
      grid-template-columns: 1fr;
    }
  }
</style>
