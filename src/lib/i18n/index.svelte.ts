// Sprachdateien: Englisch ist die Basis, jede weitere Sprache liegt als JSON daneben.
// Fehlt ein Text in einer Sprache, wird der englische genommen. Weitere Sprachen
// installiert der Nutzer als Datei (Marketplace, Import, KI); der Rust-Kern prüft sie
// und gibt sie beim Start an die Oberfläche.
import de from './locales/de.json';
import en from './locales/en.json';

type Dict = Record<string, string>;

/** Mitgelieferte Sprachen */
export const builtinLocales = ['en', 'de'];

export const locales: Record<string, Dict> = { en, de };
export const localeNames: Record<string, string> = $state(
  Object.fromEntries(Object.entries(locales).map(([code, dict]) => [code, dict['meta.language'] ?? code]))
);

/** `rev` zählt hoch, wenn sich Sprachdateien ändern, damit Texte neu gezeichnet werden. */
export const i18n = $state({ locale: 'de', rev: 0 });

/**
 * Übernimmt die installierten Sprachen. Mitgelieferte bleiben, entfernte verschwinden.
 */
export function registerLocales(list: { code: string; name: string; dict: Dict }[]) {
  for (const code of Object.keys(locales)) {
    if (!builtinLocales.includes(code) && !list.some((l) => l.code === code)) {
      delete locales[code];
      delete localeNames[code];
    }
  }
  for (const l of list) {
    if (builtinLocales.includes(l.code)) continue;
    locales[l.code] = l.dict;
    localeNames[l.code] = l.name;
  }
  if (!(i18n.locale in locales)) setLocale(null);
  i18n.rev++;
}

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
  void i18n.rev;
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
