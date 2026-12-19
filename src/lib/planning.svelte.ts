// Budgets, Prognose und Hinweise: gemeinsamer Zustand und Texte.
import { t } from './i18n/index.svelte';
import { category, categoryPath, currentMonth, formatDay, formatMoney, parseMoney } from './ledger.svelte';
import type { Alert, Scenario } from './types';

/** Ein „Was wäre wenn“ im Formular, Betrag als Text. */
export interface ScenarioDraft {
  id: number;
  label: string;
  amountText: string;
  direction: 'in' | 'out';
  /** YYYY-MM */
  start: string;
  /** Anzahl Monate oder „forever“ */
  duration: string;
}

// Szenarien gelten nur, solange die App offen ist, und landen nicht auf der Festplatte.
export const planning = $state({
  months: 12,
  scenarios: [] as ScenarioDraft[]
});

let nextId = 1;

export function newScenario(): ScenarioDraft {
  return { id: nextId++, label: '', amountText: '', direction: 'out', start: currentMonth(1), duration: '1' };
}

/** Formular → Szenario für den Rust-Kern; `null`, solange der Betrag fehlt. */
export function toScenario(d: ScenarioDraft): Scenario | null {
  const cents = parseMoney(d.amountText);
  if (!cents || !/^\d{4}-\d{2}$/.test(d.start)) return null;
  return {
    label: d.label.trim().slice(0, 80),
    amount: d.direction === 'out' ? -Math.abs(cents) : Math.abs(cents),
    start: d.start,
    months: d.duration === 'forever' ? null : Number(d.duration)
  };
}

// ---------- Hinweise ----------

const who = (a: Alert) => a.name || t('tx.unknown');

export function alertTitle(a: Alert): string {
  switch (a.kind) {
    case 'overdraft':
      return t(a.level === 'danger' && a.other ? 'alerts.overdraft.beyond' : 'alerts.overdraft.title', { name: who(a) });
    case 'budget':
      return t(a.level === 'danger' ? 'alerts.budget.over' : 'alerts.budget.warn', {
        category: category(a.name) ? categoryPath(a.name) : '–'
      });
    case 'unusual':
      return t('alerts.unusual.title', { name: who(a) });
    case 'duplicate':
      return t('alerts.duplicate.title', { name: who(a) });
    case 'price':
      return t('alerts.price.title', { name: who(a) });
    case 'cancel':
      return t('alerts.cancel.title', { name: who(a), date: formatDay(a.date) });
  }
}

export function alertText(a: Alert): string {
  switch (a.kind) {
    case 'overdraft':
      return a.other
        ? t('alerts.overdraft.textLimit', { amount: formatMoney(a.amount), date: formatDay(a.date), limit: formatMoney(a.other) })
        : t('alerts.overdraft.text', { amount: formatMoney(a.amount), date: formatDay(a.date) });
    case 'budget':
      return t('alerts.budget.text', { spent: formatMoney(a.amount), amount: formatMoney(a.other ?? 0) });
    case 'unusual':
      return t('alerts.unusual.text', {
        amount: formatMoney(Math.abs(a.amount)),
        date: formatDay(a.date),
        usual: formatMoney(Math.abs(a.other ?? 0))
      });
    case 'duplicate':
      return t('alerts.duplicate.text', { amount: formatMoney(Math.abs(a.amount)), date: formatDay(a.date) });
    case 'price':
      return t('alerts.price.text', {
        amount: formatMoney(Math.abs(a.amount)),
        previous: formatMoney(Math.abs(a.other ?? 0)),
        date: formatDay(a.date)
      });
    case 'cancel':
      return a.amount <= 0 ? t('alerts.cancel.today') : t('alerts.cancel.text', { count: a.amount });
  }
}

/** Wohin ein Klick auf den Hinweis führt. */
export function alertHref(a: Alert): string {
  switch (a.kind) {
    case 'overdraft':
      return '/prognose';
    case 'budget':
      return '/budgets';
    case 'unusual':
    case 'duplicate': {
      const d = new Date(`${a.date}T12:00:00`);
      d.setDate(d.getDate() - (a.kind === 'duplicate' ? 3 : 0));
      const from = d.toISOString().slice(0, 10);
      return `/umsaetze?suche=${encodeURIComponent(a.name)}&von=${from}&bis=${a.date}`;
    }
    case 'price':
    case 'cancel':
      return '/vertraege';
  }
}

export const alertIcon: Record<Alert['kind'], string> = {
  overdraft: 'wallet',
  budget: 'gauge',
  unusual: 'alert',
  duplicate: 'copy',
  price: 'trend',
  cancel: 'calendar'
};
