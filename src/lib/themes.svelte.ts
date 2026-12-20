// Themes wie Texture Packs: Mehrere Themes können gleichzeitig aktiv sein. Das oberste
// in der Liste gewinnt; was es nicht festlegt, kommt vom nächsten darunter. Ganz unten
// liegt immer „Finora Rot“, das jede Farbe festlegt.
//
// Ein Theme hat bis zu fünf Bereiche: `light` und `dark` (die App), `export` (PDF und
// Excel), `pdf` und `excel` (nur eins von beiden). Die Werte prüft der Rust-Kern beim
// Installieren; hier wird zur Sicherheit noch einmal gefiltert, bevor etwas in die
// Stilregeln kommt.
import aubergine from './themes/aubergine.json';
import druckfreundlich from './themes/druckfreundlich.json';
import finoraRot from './themes/finora-rot.json';
import ozean from './themes/ozean.json';
import schwarzWeiss from './themes/schwarz-weiss.json';
import wald from './themes/wald.json';
import type { Appearance } from './types';

export type ThemeText = string | Record<string, string>;
export type ThemeArea = 'light' | 'dark' | 'export' | 'pdf' | 'excel';

export interface ThemeFile {
  type: 'finora-theme';
  format: number;
  id: string;
  name: ThemeText;
  description?: ThemeText;
  author?: string;
  version: string;
  light?: Record<string, string>;
  dark?: Record<string, string>;
  export?: Record<string, string>;
  pdf?: Record<string, string>;
  excel?: Record<string, string>;
}

export interface ThemeEntry extends ThemeFile {
  builtin: boolean;
}

export const BASE_THEME = 'finora-rot';
export const AREAS: ThemeArea[] = ['light', 'dark', 'export', 'pdf', 'excel'];

/** Schlüssel, die in Exporte übernommen werden (auch aus `light`). */
export const EXPORT_KEYS = [
  'accent',
  'accent-ink',
  'ink',
  'ink-2',
  'ink-3',
  'line',
  'surface-2',
  'chart-1',
  'chart-2',
  'ok',
  'danger'
] as const;

export const builtinThemes: ThemeEntry[] = [finoraRot, schwarzWeiss, ozean, wald, aubergine, druckfreundlich].map(
  (t) => ({ ...(t as ThemeFile), builtin: true })
);

export const themeState = $state({
  /** Alle bekannten Themes: mitgelieferte und installierte */
  catalog: builtinThemes as ThemeEntry[],
  /** Aktive Themes, oberstes zuerst */
  stack: [BASE_THEME] as string[],
  /** Vorschau eines noch nicht installierten oder nicht aktiven Themes (liegt ganz oben) */
  preview: null as ThemeFile | null
});

/** Text in der gewünschten Sprache, sonst Englisch, sonst der erste. */
export function textOf(text: ThemeText | undefined, locale: string): string {
  if (!text) return '';
  if (typeof text === 'string') return text;
  return text[locale] ?? text.en ?? Object.values(text)[0] ?? '';
}

export function themeById(id: string): ThemeEntry | undefined {
  return themeState.catalog.find((t) => t.id === id);
}

/** Übernimmt die Liste aus dem Rust-Kern (mitgelieferte und installierte). */
export function setCatalog(list: ThemeEntry[]) {
  themeState.catalog = list.length ? list : builtinThemes;
  paint();
}

/** Welche Bereiche ein Theme festlegt, z. B. `['light', 'dark']`. */
export function areasOf(theme: ThemeFile): ThemeArea[] {
  return AREAS.filter((a) => Object.keys(theme[a] ?? {}).length > 0);
}

const COLOR = /^#[0-9a-f]{6}$/i;
const RADIUS = /^\d{1,2}(\.\d)?px$/;
const FONT = /^[\p{L}\p{N} ,'_-]{1,160}$/u;

function safe(key: string, value: string): boolean {
  if (key.startsWith('radius-')) return RADIUS.test(value);
  if (key === 'font') return FONT.test(value) && (value.split("'").length - 1) % 2 === 0;
  return COLOR.test(value);
}

// ---------- Abgeleitete Farben ----------
// Viele Themes (gerade von einer KI) legen nur `accent` fest. Damit Hover-Farbe,
// heller Hintergrund, Schrift auf dem Akzent und die farbige Seitenleiste dazu
// passen, leitet Finora sie pro Ebene aus dem Akzent ab, solange die Ebene sie
// nicht selbst festlegt.

type Rgb = [number, number, number];

function toRgb(hex: string): Rgb {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function toHex(c: Rgb): string {
  return `#${c.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0')).join('')}`;
}

/** Mischt `b` mit dem Anteil `share` (0 … 1) in `a`. */
function mix(a: string, b: string, share: number): string {
  const x = toRgb(a);
  const y = toRgb(b);
  return toHex([0, 1, 2].map((i) => x[i] + (y[i] - x[i]) * share) as Rgb);
}

function luminance(hex: string): number {
  const [r, g, b] = toRgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Weiß oder fast Schwarz, je nachdem, was auf `bg` besser lesbar ist. */
export function inkOn(bg: string): string {
  const l = luminance(bg);
  const onWhite = 1.05 / (l + 0.05);
  const onDark = (l + 0.05) / (luminance('#111111') + 0.05);
  return onWhite >= onDark ? '#ffffff' : '#111111';
}

/** Ergänzt fehlende Akzent- und Panel-Farben einer Ebene. */
export function derive(values: Record<string, string> | undefined, mode: 'light' | 'dark'): Record<string, string> {
  const own = values ?? {};
  const accent = own.accent;
  if (!accent || !COLOR.test(accent)) return own;
  const dark = mode === 'dark';
  const panel = own.panel && COLOR.test(own.panel) ? own.panel : dark ? mix(accent, '#000000', 0.55) : accent;
  const derived: Record<string, string> = {
    'accent-strong': dark ? mix(accent, '#ffffff', 0.25) : mix(accent, '#000000', 0.2),
    'accent-soft': dark ? mix(accent, '#000000', 0.78) : mix(accent, '#ffffff', 0.88),
    'accent-ink': inkOn(accent),
    panel,
    'panel-deep': mix(panel, '#000000', 0.3),
    'panel-ink': inkOn(panel)
  };
  return { ...derived, ...own };
}

/** Ebenen von unten nach oben. */
function layers(stack: string[] = themeState.stack, preview = themeState.preview): ThemeFile[] {
  const out: ThemeFile[] = [];
  const base = themeById(BASE_THEME);
  if (base) out.push(base);
  for (const id of [...stack].reverse()) {
    const t = themeById(id);
    if (t) out.push(t);
  }
  if (preview) out.push(preview);
  return out;
}

/** Wirksame Werte für die App in hell oder dunkel. */
export function effective(mode: 'light' | 'dark', stack?: string[], preview?: ThemeFile | null): Record<string, string> {
  const out: Record<string, string> = {};
  for (const t of layers(stack, preview === undefined ? themeState.preview : preview)) {
    for (const [k, v] of Object.entries(derive(t[mode], mode))) if (safe(k, v)) out[k] = v;
  }
  return out;
}

/**
 * Farben für einen Export. Exporte sind immer hell (zum Drucken und Teilen):
 * pro Ebene gilt erst `light`, dann `export`, dann `pdf` bzw. `excel`.
 */
export function exportPalette(format: 'pdf' | 'xlsx', stack?: string[]): Record<string, string> {
  const out: Record<string, string> = {};
  const keys = new Set<string>(EXPORT_KEYS);
  for (const t of layers(stack, null)) {
    const own = format === 'pdf' ? t.pdf : t.excel;
    for (const area of [t.light, t.export, own]) {
      for (const [k, v] of Object.entries(derive(area, 'light'))) if (keys.has(k) && COLOR.test(v)) out[k] = v;
    }
  }
  return out;
}

/** Wie {@link exportPalette}, mit den Namen, die der Rust-Kern erwartet (`chart1`, `accentInk` …). */
export function exportColors(format: 'pdf' | 'xlsx'): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(exportPalette(format))) {
    out[k.replace(/-(\w)/g, (_, c: string) => c.toUpperCase())] = v;
  }
  return out;
}

/** Bis zu vier Farben für die Vorschau in Listen. */
export function swatches(theme: ThemeFile): string[] {
  const src = { ...(theme.export ?? {}), ...(theme.pdf ?? {}), ...(theme.light ?? {}) };
  const picks = ['accent', 'bg', 'surface', 'chart-1', 'chart-2', 'ink'];
  const out: string[] = [];
  for (const k of picks) {
    const v = src[k];
    if (v && COLOR.test(v) && !out.includes(v)) out.push(v);
    if (out.length === 4) break;
  }
  return out;
}

// ---------- Anwenden ----------

let media: MediaQueryList | null = null;
let appearance: Appearance = 'system';

function mode(): 'light' | 'dark' {
  if (appearance !== 'system') return appearance;
  return media?.matches ? 'dark' : 'light';
}

function block(selector: string, values: Record<string, string>): string {
  const lines = Object.entries(values).map(([k, v]) => `  --${k}: ${v};`);
  return `${selector} {\n${lines.join('\n')}\n}`;
}

/** Stilregeln für den Stapel; `html:root[...]` überlagert die Grundwerte in app.css. */
export function themeCss(stack?: string[], preview?: ThemeFile | null): string {
  return [
    block("html:root[data-mode='light']", effective('light', stack, preview)),
    block("html:root[data-mode='dark']", effective('dark', stack, preview))
  ].join('\n');
}

function paint() {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.dataset.mode = mode();
  root.dataset.theme = themeState.stack[0] ?? BASE_THEME;
  let el = document.getElementById('finora-theme') as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement('style');
    el.id = 'finora-theme';
    document.head.appendChild(el);
  }
  el.textContent = themeCss();
}

export function applyThemes(stack: string[], next: Appearance) {
  themeState.stack = stack.length ? [...stack] : [BASE_THEME];
  appearance = next;
  if (!media && typeof window !== 'undefined') {
    media = window.matchMedia('(prefers-color-scheme: dark)');
    media.addEventListener('change', paint);
  }
  paint();
}

/** Zeigt ein Theme probeweise (ganz oben), `null` beendet die Vorschau. */
export function previewTheme(theme: ThemeFile | null) {
  themeState.preview = theme;
  paint();
}

/** Aktueller Modus der App (für Vorschauen). */
export function currentMode(): 'light' | 'dark' {
  return mode();
}
