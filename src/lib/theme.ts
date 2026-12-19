// Themes und Hell/Dunkel. Ein Theme ist (vorerst) ein Satz CSS-Variablen in app.css.
// Später kommen importierbare Theme-Dateien dazu, die sich nach Priorität überlagern.
import type { Appearance } from './types';

export const themes = ['finora-rot', 'schwarz-weiss'] as const;

let media: MediaQueryList | null = null;
let current: Appearance = 'system';

function resolve(): 'light' | 'dark' {
  if (current !== 'system') return current;
  return media?.matches ? 'dark' : 'light';
}

function paint() {
  document.documentElement.dataset.mode = resolve();
}

export function applyTheme(theme: string, appearance: Appearance) {
  const root = document.documentElement;
  root.dataset.theme = (themes as readonly string[]).includes(theme) ? theme : 'finora-rot';
  current = appearance;
  if (!media) {
    media = window.matchMedia('(prefers-color-scheme: dark)');
    media.addEventListener('change', paint);
  }
  paint();
}

/** CSS-Variablen, die Exporte (PDF, Excel) übernehmen. */
const exportVars = {
  accent: '--accent',
  accentInk: '--accent-ink',
  ink: '--ink',
  ink2: '--ink-2',
  ink3: '--ink-3',
  line: '--line',
  surface2: '--surface-2',
  chart1: '--chart-1',
  chart2: '--chart-2',
  ok: '--ok',
  danger: '--danger'
} as const;

/**
 * Farben des aktiven Themes in der hellen Variante, auch wenn die App gerade
 * dunkel ist: Exporte sind zum Drucken und Teilen gedacht. Gelesen wird direkt
 * aus den Stilregeln, die Regel des Themes überlagert die allgemeine.
 */
export function exportColors(): Record<string, string> {
  const theme = document.documentElement.dataset.theme ?? 'finora-rot';
  const base = ':root[data-mode=light]';
  const own = `:root[data-theme=${theme}][data-mode=light]`;
  const general: Record<string, string> = {};
  const themed: Record<string, string> = {};
  for (const sheet of Array.from(document.styleSheets)) {
    let rules: CSSRuleList;
    try {
      rules = sheet.cssRules;
    } catch {
      continue;
    }
    for (const rule of Array.from(rules)) {
      if (!(rule instanceof CSSStyleRule)) continue;
      const selector = rule.selectorText.replace(/["'\s]/g, '');
      const target = selector === base ? general : selector === own ? themed : null;
      if (!target) continue;
      for (const [key, name] of Object.entries(exportVars)) {
        const value = rule.style.getPropertyValue(name).trim();
        if (value) target[key] = value;
      }
    }
  }
  return { ...general, ...themed };
}
