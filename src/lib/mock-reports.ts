// Browser-Attrappe für Monats- und Jahresberichte (nur für die Vorschau ohne
// Tauri). Rechnet wie der Rust-Kern (src-tauri/src/ledger/reports.rs); der
// Export schreibt im Browser keine Datei und gibt nur den Pfad zurück.
import { ledgerMock, ledgerTxs } from './mock-ledger';
import { planningMock } from './mock-planning';
import { wealthMock } from './mock-wealth';
import type {
  Budget,
  Category,
  Goals,
  NetWorth,
  Period,
  PeriodKind,
  Report,
  ReportCategoryLine,
  ReportPayee,
  ReportPoint,
  ReportTotals,
  Transaction
} from './types';

const pad = (n: number) => String(n).padStart(2, '0');
const iso = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const today = () => iso(new Date());
const unwrap = <T>(r: { handled: boolean; value?: unknown }) => r.value as T;
const fail = (): never => {
  throw { code: 'invalid', message: 'period', detail: 'period' };
};

function bounds(kind: PeriodKind, key: string): [string, string] {
  if (kind === 'month' && /^\d{4}-(0[1-9]|1[0-2])$/.test(key)) {
    const [y, m] = key.split('-').map(Number);
    return [`${key}-01`, iso(new Date(y, m, 0))];
  }
  if (kind === 'year' && /^\d{4}$/.test(key)) return [`${key}-01-01`, `${key}-12-31`];
  return fail();
}

function previousKey(kind: PeriodKind, key: string): string {
  if (kind === 'year') return String(Number(key) - 1);
  const [y, m] = key.split('-').map(Number);
  const d = new Date(y, m - 2, 1);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}`;
}

function period(kind: PeriodKind, key: string): Period {
  const [from, to] = bounds(kind, key);
  return { kind, key, from, to, complete: to < today() };
}

function context() {
  const cats = unwrap<Category[]>(ledgerMock('categories_list', {}));
  const byId = new Map(cats.map((c) => [c.id, c]));
  const transfer = (t: Transaction) => !!t.categoryId && byId.get(t.categoryId)?.kind === 'transfer';
  const top = (t: Transaction) => {
    if (!t.categoryId) return null;
    return byId.get(t.categoryId)?.parentId ?? t.categoryId;
  };
  return { transfer, top };
}

function inRange(p: Period): Transaction[] {
  const { transfer } = context();
  return ledgerTxs().filter((t) => t.bookingDate >= p.from && t.bookingDate <= p.to && !transfer(t));
}

function totals(txs: Transaction[]): ReportTotals {
  const income = txs.filter((t) => t.amount > 0).reduce((s, t) => s + t.amount, 0);
  const expense = txs.filter((t) => t.amount < 0).reduce((s, t) => s + t.amount, 0);
  const net = income + expense;
  return {
    income,
    expense,
    net,
    rate: income > 0 ? Math.round((net * 1000) / income) / 10 : null,
    count: txs.length
  };
}

function lines(now: Transaction[], before: Transaction[], expense: boolean, budgets: Map<string, number>): ReportCategoryLine[] {
  const { top } = context();
  const pick = (t: Transaction) => (expense ? t.amount < 0 : t.amount > 0);
  const sum = (txs: Transaction[]) => {
    const m = new Map<string | null, { amount: number; count: number }>();
    for (const t of txs.filter(pick)) {
      const k = top(t);
      const e = m.get(k) ?? { amount: 0, count: 0 };
      e.amount += t.amount;
      e.count += 1;
      m.set(k, e);
    }
    return m;
  };
  const a = sum(now);
  const b = sum(before);
  const total = [...a.values()].reduce((s, e) => s + e.amount, 0);
  const ids = new Set([...a.keys(), ...b.keys()]);
  return [...ids]
    .map((id) => {
      const amount = a.get(id)?.amount ?? 0;
      return {
        categoryId: id,
        amount,
        previous: b.get(id)?.amount ?? 0,
        share: total ? Math.round((amount * 1000) / total) / 10 : 0,
        count: a.get(id)?.count ?? 0,
        budget: id ? (budgets.get(id) ?? null) : null
      };
    })
    .sort((x, y) => Math.abs(y.amount) - Math.abs(x.amount) || Math.abs(y.previous) - Math.abs(x.previous));
}

function series(p: Period, txs: Transaction[]): ReportPoint[] {
  const keys: string[] = [];
  if (p.kind === 'month') {
    const days = Number(p.to.slice(8, 10));
    for (let d = 1; d <= days; d++) keys.push(`${p.key}-${pad(d)}`);
  } else {
    for (let m = 1; m <= 12; m++) keys.push(`${p.key}-${pad(m)}`);
  }
  const len = p.kind === 'month' ? 10 : 7;
  return keys.map((key) => {
    const own = txs.filter((t) => t.bookingDate.slice(0, len) === key);
    return {
      key,
      income: own.filter((t) => t.amount > 0).reduce((s, t) => s + t.amount, 0),
      expense: own.filter((t) => t.amount < 0).reduce((s, t) => s + t.amount, 0)
    };
  });
}

function payees(txs: Transaction[]): ReportPayee[] {
  const m = new Map<string, ReportPayee>();
  for (const t of txs) {
    const name = t.counterparty?.trim();
    if (t.amount >= 0 || !name) continue;
    const k = name.toLowerCase();
    const e = m.get(k) ?? { name, amount: 0, count: 0 };
    e.amount += t.amount;
    e.count += 1;
    m.set(k, e);
  }
  return [...m.values()].sort((a, b) => a.amount - b.amount || a.name.localeCompare(b.name)).slice(0, 10);
}

function report(kind: PeriodKind, key: string): Report {
  const p = period(kind, key);
  const prev = period(kind, previousKey(kind, key));
  const now = inRange(p);
  const before = inRange(prev);
  const budgets = new Map<string, number>(
    kind === 'month'
      ? unwrap<Budget[]>(planningMock('budgets_list', { month: key })).map((b) => [b.categoryId, b.amount])
      : []
  );
  const goals = unwrap<Goals>(wealthMock('goals_list', {}));
  const saved = goals.goals
    .flatMap((g) => g.entries)
    .filter((e) => e.date >= p.from && e.date <= p.to)
    .reduce((s, e) => s + e.amount, 0);
  let netWorth: number | null = null;
  let netWorthChange: number | null = null;
  if (p.from <= today()) {
    const nw = unwrap<NetWorth>(wealthMock('net_worth', {}));
    const end = (p.to < today() ? p.to : today()).slice(0, 7);
    const prevEnd = (prev.to < today() ? prev.to : today()).slice(0, 7);
    const at = (m: string) => nw.history.find((h) => h.month === m)?.net ?? null;
    netWorth = at(end);
    const b = at(prevEnd);
    netWorthChange = netWorth !== null && b !== null ? netWorth - b : null;
  }
  const all = ledgerTxs();
  const first = all.map((t) => t.bookingDate).sort()[0];
  return {
    period: p,
    previous: prev,
    totals: totals(now),
    previousTotals: totals(before),
    expenses: lines(now, before, true, budgets),
    income: lines(now, before, false, budgets),
    series: series(p, now),
    previousSeries: series(prev, before),
    payees: payees(now),
    largest: now
      .filter((t) => t.amount < 0)
      .sort((a, b) => a.amount - b.amount)
      .slice(0, 10),
    uncategorized: all.filter((t) => !t.categoryId && t.bookingDate >= p.from && t.bookingDate <= p.to).length,
    saved,
    netWorth,
    netWorthChange,
    firstMonth: first ? first.slice(0, 7) : null
  };
}

export function reportsMock(cmd: string, args: Record<string, any>): { handled: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'report_get':
      return ok(report(args.kind, args.key));
    case 'report_export':
      // Kontrolle in der Vorschau: was an den Rust-Kern ginge
      console.info('report_export', args);
      return ok(args.path);
    case 'export_open':
    case 'export_reveal':
      return ok();
    default:
      return { handled: false };
  }
}
