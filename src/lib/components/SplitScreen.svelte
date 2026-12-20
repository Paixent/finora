<!--
  Zweigeteilter Bildschirm für Einrichtung und Sperre.
  Links das „Sparbuch“: rote Fläche mit Linien wie in einem Kontobuch.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { app } from '$lib/app.svelte';

  let { children }: { children: Snippet } = $props();
</script>

<div class="split">
  <aside class="passbook" aria-hidden="true">
    <div class="brand">
      <span class="word">{t('app.name')}</span>
      <span class="sub">{t('app.subtitle')}</span>
    </div>
    {#if app.status}
      <span class="version">{app.status.version}</span>
    {/if}
  </aside>
  <main class="side">
    <div class="column">
      {@render children()}
    </div>
  </main>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: minmax(320px, 40%) 1fr;
    height: 100vh;
  }

  .passbook {
    position: relative;
    overflow: hidden;
    color: var(--panel-ink);
    background-color: var(--panel);
    background-image:
      linear-gradient(to right, transparent 63px, var(--rule) 63px 64px, transparent 64px 68px, var(--rule) 68px 69px, transparent 69px),
      repeating-linear-gradient(to bottom, transparent 0 39px, var(--rule-soft) 39px 40px),
      linear-gradient(to bottom, var(--panel), var(--panel-deep));
    /* Linien des Kontobuchs in der Schriftfarbe: hell auf dunklem Feld, dunkel auf hellem. */
    --rule: color-mix(in srgb, var(--panel-ink) 22%, transparent);
    --rule-soft: color-mix(in srgb, var(--panel-ink) 11%, transparent);
  }

  .brand {
    position: absolute;
    left: 96px;
    right: 32px;
    /* Die Schrift sitzt auf einer Linie des Kontobuchs. */
    top: calc(40px * 6 - 66px);
    display: flex;
    flex-direction: column;
  }

  .word {
    font-size: 76px;
    line-height: 80px;
    font-weight: 720;
    letter-spacing: -0.045em;
  }

  .sub {
    margin-top: 2px;
    font-size: var(--text-l);
    line-height: 40px;
    opacity: 0.85;
    letter-spacing: 0.01em;
  }

  .version {
    position: absolute;
    left: 96px;
    bottom: 22px;
    font-size: var(--text-xs);
    opacity: 0.7;
  }

  .side {
    display: grid;
    place-items: center;
    overflow-y: auto;
    padding: 48px 32px;
  }

  .column {
    width: 100%;
    max-width: 440px;
  }

  @media (max-width: 860px) {
    .split {
      grid-template-columns: 1fr;
      grid-template-rows: 180px 1fr;
    }
    .brand {
      top: calc(40px * 3 - 66px);
    }
    .word {
      font-size: 56px;
    }
  }
</style>
