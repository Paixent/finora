// Konten und Kategorien für alle Seiten, dazu Formatierung von Geld und Datum.
import { api } from './api';
import { has, i18n, t } from './i18n/index.svelte';
import type { Account, AccountKind, Category } from './types';

export const accountKinds: AccountKind[] = ['giro', 'savings', 'credit_card', 'cash', 'paypal', 'depot', 'other'];

export const ledger = $state({
  accounts: [] as Account[],
  categories: [] as Category[],
  loaded: false
});

export async function loadLedger() {
  const [accounts, categories] = await Promise.all([api.accounts(), api.categories()]);
  ledger.accounts = accounts;
  ledger.categories = categories;
  ledger.loaded = true;
}

export async function refreshAccounts() {
  ledger.accounts = await api.accounts();
}

export async function refreshCategories() {
  ledger.categories = await api.categories();
}

// ---------- Kategorien ----------

export function category(id: string | null | undefined): Category | undefined {
  return id ? ledger.categories.find((c) => c.id === id) : undefined;
}

/** Eigener Name oder übersetzter Name der Standard-Kategorie. */
export function categoryName(c: Category | string | null | undefined): string {
  const cat = typeof c === 'string' ? category(c) : c;
  if (!cat) return t('category.none');
  if (cat.name) return cat.name;
  const key = `category.${cat.builtinKey}`;
  return cat.builtinKey && has(key) ? t(key) : (cat.builtinKey ?? '?');
}

/** „Essen & Trinken › Supermarkt“ */
export function categoryPath(id: string | null | undefined): string {
  const c = category(id);
  if (!c) return t('category.none');
  const parent = category(c.parentId);
  return parent ? `${categoryName(parent)} › ${categoryName(c)}` : categoryName(c);
}

/** Farbe der Kategorie, sonst die der Oberkategorie. */
export function categoryColor(id: string | null | undefined): string {
  const c = category(id);
  if (!c) return 'var(--line-strong)';
  return c.color ?? category(c.parentId)?.color ?? 'var(--ink-3)';
}

export function topCategories(): Category[] {
  return ledger.categories.filter((c) => !c.parentId);
}

export function childCategories(parentId: string): Category[] {
  return ledger.categories.filter((c) => c.parentId === parentId);
}

// ---------- Konten ----------

export function account(id: string | null | undefined): Account | undefined {
  return id ? ledger.accounts.find((a) => a.id === id) : undefined;
}

export function accountName(id: string | null | undefined): string {
  return account(id)?.name ?? '–';
}

/** IBAN in Vierergruppen. */
export function formatIban(iban: string | null | undefined): string {
  return (iban ?? '').replace(/(.{4})/g, '$1 ').trim();
}

// ---------- Geld ----------

const moneyFormats = new Map<string, Intl.NumberFormat>();

/** Cent → „1.234,56 €“ (mit `sign` immer mit Vorzeichen). */
export function formatMoney(cents: number, currency = 'EUR', sign = false): string {
  const key = `${i18n.locale}|${currency}|${sign}`;
  let f = moneyFormats.get(key);
  if (!f) {
    try {
      f = new Intl.NumberFormat(i18n.locale, {
        style: 'currency',
        currency,
        signDisplay: sign ? 'exceptZero' : 'auto'
      });
    } catch {
      f = new Intl.NumberFormat(i18n.locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    }
    moneyFormats.set(key, f);
  }
  return f.format(cents / 100);
}

/** Eingabe wie „12,50“, „-1.200“ oder „1,200.50“ → Cent. `null` bei ungültiger Eingabe. */
export function parseMoney(input: string): number | null {
  let s = input.replace(/[\s€$£]/g, '').replace(/[\u2212\u2013]/g, '-');
  if (!s) return null;
  let negative = false;
  if (s.startsWith('-')) {
    negative = true;
    s = s.slice(1);
  } else if (s.startsWith('+')) {
    s = s.slice(1);
  }
  if (!/^[\d.,]+$/.test(s)) return null;
  const last = Math.max(s.lastIndexOf(','), s.lastIndexOf('.'));
  let int = s;
  let frac = '';
  if (last >= 0 && s.length - last - 1 <= 2) {
    int = s.slice(0, last);
    frac = s.slice(last + 1);
  }
  int = int.replace(/[.,]/g, '');
  if (int === '' && frac === '') return null;
  const cents = Number(int || '0') * 100 + Number((frac + '00').slice(0, 2));
  if (!Number.isFinite(cents)) return null;
  return negative ? -cents : cents;
}

/** Cent → Eingabetext ohne Währung, z. B. „-12,50“. */
export function moneyInput(cents: number): string {
  return new Intl.NumberFormat(i18n.locale, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
    useGrouping: false
  }).format(cents / 100);
}

// ---------- Datum ----------

function localDate(iso: string): Date {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, (m ?? 1) - 1, d ?? 1);
}

/** „2026-12-15“ → „15. Dez. 2026“ */
export function formatDay(iso: string | null | undefined, style: 'short' | 'medium' | 'long' = 'medium'): string {
  if (!iso) return '–';
  if (style === 'short') {
    return new Intl.DateTimeFormat(i18n.locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(localDate(iso));
  }
  return new Intl.DateTimeFormat(i18n.locale, { dateStyle: style }).format(localDate(iso));
}

/** Überschrift für einen Tag in der Umsatzliste: „Heute“, „Gestern“ oder „Mo., 14. Dezember“. */
export function dayHeading(iso: string): string {
  const today = isoDate(new Date());
  const yesterday = isoDate(new Date(Date.now() - 86_400_000));
  if (iso === today) return t('common.today');
  if (iso === yesterday) return t('common.yesterday');
  const d = localDate(iso);
  const sameYear = d.getFullYear() === new Date().getFullYear();
  return new Intl.DateTimeFormat(i18n.locale, {
    weekday: 'short',
    day: 'numeric',
    month: 'long',
    year: sameYear ? undefined : 'numeric'
  }).format(d);
}

/** „2026-12“ → „Dezember 2026“ */
export function monthLabel(month: string): string {
  return new Intl.DateTimeFormat(i18n.locale, { month: 'long', year: 'numeric' }).format(localDate(`${month}-01`));
}

export function isoDate(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function currentMonth(offset = 0): string {
  const d = new Date();
  d.setDate(1);
  d.setMonth(d.getMonth() + offset);
  return isoDate(d).slice(0, 7);
}

/** Erster und letzter Tag eines Monats `YYYY-MM`. */
export function monthRange(month: string): { from: string; to: string } {
  const [y, m] = month.split('-').map(Number);
  return { from: `${month}-01`, to: isoDate(new Date(y, m, 0)) };
}
