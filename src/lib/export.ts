// Kontext für Exporte (PDF, Excel): Texte, Zahlen- und Datumsformat der eingestellten
// Sprache, Kategorienamen und die Farben des aktiven Themes. Die Zahlen selbst rechnet
// der Rust-Kern, so steht im Export dasselbe wie in der App.
import { i18n, locales } from './i18n/index.svelte';
import { categoryColor, categoryName, ledger, monthLabel } from './ledger.svelte';
import { exportColors } from './themes.svelte';
import type { ExportContext, ExportFormat, PeriodKind } from './types';

/** Alle Texte unter `export.*` ohne den Präfix; fehlende kommen aus Englisch. */
function labels(): Record<string, string> {
  const out: Record<string, string> = {};
  for (const dict of [locales.en, locales[i18n.locale] ?? {}]) {
    for (const [key, value] of Object.entries(dict)) {
      if (key.startsWith('export.')) out[key.slice('export.'.length)] = value;
    }
  }
  return out;
}

/** Zahlenformat aus Intl, z. B. `1.234,50 €` → Komma, Punkt und ` €` dahinter. */
export function numberFormat(locale: string): ExportContext['number'] {
  const parts = new Intl.NumberFormat(locale, { style: 'currency', currency: 'EUR' }).formatToParts(-1234.5);
  const out = { decimal: ',', group: '.', prefix: '', suffix: '', percent: '' };
  let seenDigits = false;
  for (const p of parts) {
    if (p.type === 'integer' || p.type === 'fraction') seenDigits = true;
    else if (p.type === 'decimal') out.decimal = p.value;
    else if (p.type === 'group') out.group = p.value;
    else if (p.type === 'currency' || p.type === 'literal') {
      if (seenDigits) out.suffix += p.value;
      else out.prefix += p.value;
    }
  }
  let afterDigits = false;
  for (const p of new Intl.NumberFormat(locale, { style: 'percent' }).formatToParts(0.5)) {
    if (p.type === 'integer') afterDigits = true;
    else if (afterDigits && (p.type === 'literal' || p.type === 'percentSign')) out.percent += p.value;
  }
  out.percent ||= '%';
  return out;
}

/** Datumsmuster wie `DD.MM.YYYY` oder `MM/DD/YYYY`. */
export function datePattern(locale: string): string {
  const parts = new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).formatToParts(
    new Date(2026, 11, 24)
  );
  return parts
    .map((p) => (p.type === 'day' ? 'DD' : p.type === 'month' ? 'MM' : p.type === 'year' ? 'YYYY' : p.value))
    .join('');
}

/** „2026-12“ → „Dezember 2026“, „2026“ bleibt „2026“. */
export function periodLabel(kind: PeriodKind, key: string): string {
  return kind === 'month' ? monthLabel(key) : key;
}

/** Kurze Monatsnamen für die Jahresansicht, z. B. „Jan.“. */
export function shortMonths(locale: string): string[] {
  const f = new Intl.DateTimeFormat(locale, { month: 'short' });
  return Array.from({ length: 12 }, (_, m) => f.format(new Date(2026, m, 1)));
}

export function exportContext(
  kind: PeriodKind,
  key: string,
  previousKey: string,
  days: number,
  format: ExportFormat
): ExportContext {
  const locale = i18n.locale;
  const categories: ExportContext['categories'] = {};
  for (const c of ledger.categories) {
    const color = categoryColor(c.id);
    categories[c.id] = { name: categoryName(c), color: color.startsWith('#') ? color : null };
  }
  return {
    lang: locale,
    labels: labels(),
    number: numberFormat(locale),
    datePattern: datePattern(locale),
    periodLabel: periodLabel(kind, key),
    previousLabel: periodLabel(kind, previousKey),
    pointLabels: kind === 'year' ? shortMonths(locale) : Array.from({ length: days }, (_, i) => String(i + 1)),
    categories,
    theme: exportColors(format)
  };
}
