// Verträge, Abos und Ratenkäufe: Auswahllisten und Beschriftungen.
import { t } from './i18n/index.svelte';
import type { ContractKind, Interval, NoticeUnit, PlanKind } from './types';

export const intervals: Interval[] = ['weekly', 'biweekly', 'monthly', 'quarterly', 'half_yearly', 'yearly'];
export const contractKinds: ContractKind[] = ['subscription', 'contract', 'insurance', 'standing_order', 'loan', 'income', 'other'];
export const planKinds: PlanKind[] = ['installment', 'bnpl', 'loan'];
export const noticeUnits: NoticeUnit[] = ['days', 'weeks', 'months'];
export const renewalOptions = [0, 1, 3, 6, 12, 24];

export const intervalName = (i: Interval) => t(`contracts.interval.${i}`);
export const contractKindName = (k: ContractKind) => t(`contracts.kind.${k}`);
export const planKindName = (k: PlanKind) => t(`plans.kind.${k}`);

/** Symbol je Vertragsart */
export const contractIcon: Record<ContractKind, string> = {
  subscription: 'refresh',
  contract: 'file',
  insurance: 'shield',
  standing_order: 'swap',
  loan: 'bank',
  income: 'wallet',
  other: 'file'
};

/** Tage bis zu einem Datum `YYYY-MM-DD` (negativ = vorbei). */
export function daysUntil(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  const target = Date.UTC(y, m - 1, d);
  const now = new Date();
  const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  return Math.round((target - today) / 86_400_000);
}

/** Datum `n` Rhythmen nach `iso` (Monate vom Startdatum aus gezählt, wie im Rust-Kern). */
export function stepDate(iso: string, interval: Interval, n: number): string {
  const [y, m, d] = iso.split('-').map(Number);
  const pad = (x: number) => String(x).padStart(2, '0');
  const days = interval === 'weekly' ? 7 : interval === 'biweekly' ? 14 : 0;
  if (days) {
    const x = new Date(Date.UTC(y, m - 1, d + days * n));
    return `${x.getUTCFullYear()}-${pad(x.getUTCMonth() + 1)}-${pad(x.getUTCDate())}`;
  }
  const step = { monthly: 1, quarterly: 3, half_yearly: 6, yearly: 12 }[interval as 'monthly'] * n;
  const total = m - 1 + step;
  const year = y + Math.floor(total / 12);
  const month = total % 12;
  const last = new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
  return `${year}-${pad(month + 1)}-${pad(Math.min(d, last))}`;
}
