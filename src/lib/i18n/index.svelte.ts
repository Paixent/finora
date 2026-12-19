// Sprachdateien: Englisch ist die Basis, jede weitere Sprache liegt als JSON daneben.
// Fehlt ein Text in einer Sprache, wird der englische genommen.
import de from './locales/de.json';
import en from './locales/en.json';

type Dict = Record<string, string>;

export const locales: Record<string, Dict> = { en, de };
export const localeNames: Record<string, string> = Object.fromEntries(
  Object.entries(locales).map(([code, dict]) => [code, dict['meta.language'] ?? code])
);

export const i18n = $state({ locale: 'de' });

/** Systemsprache, falls vorhanden, sonst Deutsch. */
export function systemLocale(): string {
  const langs = typeof navigator !== 'undefined' ? navigator.languages ?? [navigator.language] : [];
  for (const lang of langs) {
    const code = lang.toLowerCase().split('-')[0];
    if (code in locales) return code;
  }
  return 'de';
}

export function setLocale(code: string | null | undefined) {
  i18n.locale = code && code in locales ? code : systemLocale();
  if (typeof document !== 'undefined') document.documentElement.lang = i18n.locale;
}

/**
 * Text zum Schlüssel, Platzhalter wie {count} werden ersetzt.
 * Für `count === 1` gibt es optional eine Einzahl unter `<key>.one`.
 */
export function t(key: string, params: Record<string, string | number> = {}): string {
  if (params.count === 1 && has(`${key}.one`)) key = `${key}.one`;
  const text = locales[i18n.locale]?.[key] ?? locales.en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name: string) =>
    name in params ? String(params[name]) : `{${name}}`
  );
}

/** Prüft, ob es einen Text gibt (für optionale Übersetzungen). */
export function has(key: string): boolean {
  return key in (locales[i18n.locale] ?? {}) || key in locales.en;
}

export function formatDateTime(iso: string): string {
  const d = new Date(iso);
  return new Intl.DateTimeFormat(i18n.locale, {
    dateStyle: 'medium',
    timeStyle: 'medium'
  }).format(d);
}

export function formatDate(iso: string): string {
  return new Intl.DateTimeFormat(i18n.locale, { dateStyle: 'long' }).format(new Date(iso));
}
