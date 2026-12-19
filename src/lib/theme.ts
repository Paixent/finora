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
