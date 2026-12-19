// Browser-Attrappe für Verträge, Abos und Ratenkäufe (nur für die Vorschau ohne
// Tauri). Rechnet vereinfacht wie der Rust-Kern (src-tauri/src/ledger/recurring.rs,
// contracts.rs, plans.rs, commitments.rs).
import { stepDate } from './commitments';
import { ledgerTxs } from './mock-ledger';
import type {
  CommitmentsSummary,
  Contract,
  ContractInput,
  ContractKind,
  Interval,
  Plan,
  PlanInput,
  RecurringSuggestion,
  Transaction
} from './types';

const params = new URLSearchParams(location.search);
const stamp = () => new Date().toISOString();
let seq = 1;
const id = () => `c${(seq++).toString(36)}${Math.random().toString(36).slice(2, 8)}`;
const fail = (field: string) => {
  throw { code: 'invalid', message: field, detail: field };
};

const pad = (n: number) => String(n).padStart(2, '0');
const iso = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const today = () => iso(new Date());
const dayNum = (s: string) => {
  const [y, m, d] = s.split('-').map(Number);
  return Date.UTC(y, m - 1, d) / 86_400_000;
};
const addDays = (s: string, n: number) => {
  const [y, m, d] = s.split('-').map(Number);
  const x = new Date(Date.UTC(y, m - 1, d + n));
  return `${x.getUTCFullYear()}-${pad(x.getUTCMonth() + 1)}-${pad(x.getUTCDate())}`;
};
const addMonths = (s: string, n: number) => stepDate(s, 'monthly', n);

const fold = (s: string) =>
  s
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/ß/g, 'ss')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();

const nameKey = (s: string) =>
  fold(s)
    .split(' ')
    .map((w) => w.replace(/[0-9]/g, ''))
    .filter((w) => /[a-z]/.test(w))
    .join(' ');

const ranges: Record<Interval, [number, number, number, number]> = {
  // von, bis (Tage), Mindestzahl, Tage je Rhythmus
  weekly: [5, 9, 4, 7],
  biweekly: [12, 16, 4, 14],
  monthly: [25, 35, 3, 30.44],
  quarterly: [80, 100, 2, 91.31],
  half_yearly: [170, 195, 2, 182.62],
  yearly: [345, 385, 2, 365.25]
};
const perMonth: Record<Interval, [number, number]> = {
  weekly: [52, 12],
  biweekly: [26, 12],
  monthly: [1, 1],
  quarterly: [1, 3],
  half_yearly: [1, 6],
  yearly: [1, 12]
};
const monthly = (i: Interval, amount: number) => {
  const [num, den] = perMonth[i];
  const v = amount * num;
  return v >= 0 ? Math.floor((v + Math.floor(den / 2)) / den) : -Math.floor((-v + Math.floor(den / 2)) / den);
};

function nextOnOrAfter(anchor: string, interval: Interval, from: string): string {
  if (anchor >= from) return anchor;
  for (let n = 1; n < 5000; n++) {
    const d = stepDate(anchor, interval, n);
    if (d >= from) return d;
  }
  return anchor;
}

// ---------- Zustand ----------

type StoredContract = Omit<
  Contract,
  'lastDate' | 'lastAmount' | 'previousAmount' | 'currentAmount' | 'monthly' | 'payments' | 'paidLastYear' | 'dueDate' | 'currentTermEnd' | 'cancelBy' | 'active'
>;
type StoredPlan = Omit<Plan, 'total' | 'interest' | 'paidCount' | 'paidAmount' | 'remainingAmount' | 'nextDate' | 'nextAmount' | 'endDate' | 'done' | 'monthly'>;

let contracts: StoredContract[] = [];
let plans: StoredPlan[] = [];
const dismissed = new Set<string>();

// ---------- Erkennen ----------

function guess(categoryId: string | null, bookingText: string | null, income: boolean): ContractKind {
  const key = categoryId?.replace(/^b-/, '') ?? '';
  if (key === 'subscriptions') return 'subscription';
  if (key === 'insurance') return 'insurance';
  if (key === 'loans') return 'loan';
  if (['rent', 'utilities', 'internet', 'fitness'].includes(key)) return 'contract';
  if (income) return 'income';
  if (bookingText && fold(bookingText).includes('dauerauftrag')) return 'standing_order';
  return 'contract';
}

function detect(): RecurringSuggestion[] {
  const now = today();
  const since = addMonths(now, -15).slice(0, 8) + '01';
  const groups = new Map<string, Transaction[]>();
  for (const t of ledgerTxs()) {
    if (t.bookingDate < since || !t.counterparty || !t.amount) continue;
    if (t.categoryId === 'b-transfer' || t.categoryId === 'b-cash') continue;
    const key = nameKey(t.counterparty);
    if (key.replace(/[^a-z]/g, '').length < 2) continue;
    const g = `${t.amount > 0 ? 'in' : 'out'}|${key}`;
    groups.set(g, [...(groups.get(g) ?? []), t]);
  }
  const out: RecurringSuggestion[] = [];
  for (const [g, list] of groups) {
    const [dir, key] = g.split('|');
    // Betragsstufen wie im Rust-Kern
    const sorted = list.slice().sort((a, b) => Math.abs(a.amount) - Math.abs(b.amount));
    const clusters: Transaction[][] = [];
    for (const t of sorted) {
      const c = clusters[clusters.length - 1];
      const fits = c && Math.abs(t.amount) * 100 <= Math.abs(c[c.length - 1].amount) * 125 && Math.abs(t.amount) * 100 <= Math.abs(c[0].amount) * 160;
      if (fits) c.push(t);
      else clusters.push([t]);
    }
    for (const raw of clusters) {
      const c = raw.slice().sort((a, b) => a.bookingDate.localeCompare(b.bookingDate)).filter((t, i, a) => !i || a[i - 1].bookingDate !== t.bookingDate);
      if (c.length < 2) continue;
      const gaps = c.slice(1).map((t, i) => dayNum(t.bookingDate) - dayNum(c[i].bookingDate));
      const median = gaps.slice().sort((a, b) => a - b)[Math.floor(gaps.length / 2)];
      const interval = (Object.keys(ranges) as Interval[]).find((i) => median >= ranges[i][0] && median <= ranges[i][1]);
      if (!interval) continue;
      const [lo, hi, min, days] = ranges[interval];
      if (c.length < min) continue;
      const fitting = gaps.filter((x) => (x >= lo && x <= hi) || (x >= 2 * lo && x <= 2 * hi)).length;
      if (fitting * 4 < gaps.length * 3) continue;
      const last = c[c.length - 1];
      if (dayNum(now) - dayNum(last.bookingDate) > days * 1.5 + 7) continue;
      const prev = c[c.length - 2];
      const cats = new Map<string, number>();
      for (const t of c) if (t.categoryId) cats.set(t.categoryId, (cats.get(t.categoryId) ?? 0) + 1);
      const categoryId = [...cats].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
      out.push({
        key: `${dir}|${key}|${interval}`,
        name: last.counterparty!.trim(),
        pattern: key,
        kind: guess(categoryId, last.bookingText, dir === 'in'),
        interval,
        amount: last.amount,
        previousAmount: prev.amount !== last.amount ? prev.amount : null,
        monthly: monthly(interval, last.amount),
        count: c.length,
        firstDate: c[0].bookingDate,
        lastDate: last.bookingDate,
        nextDate: stepDate(last.bookingDate, interval, 1),
        accountId: last.accountId,
        categoryId,
        samples: c
          .slice(-6)
          .reverse()
          .map((t) => ({ date: t.bookingDate, amount: t.amount }))
      });
    }
  }
  return out.sort((a, b) => Math.abs(b.monthly) - Math.abs(a.monthly) || a.name.localeCompare(b.name));
}

function suggestions(): RecurringSuggestion[] {
  return detect()
    .filter((s) => !dismissed.has(s.key))
    .filter((s) => !contracts.some((c) => c.matchPattern && c.amount > 0 === s.amount > 0 && s.pattern.includes(fold(c.matchPattern))));
}

// ---------- Verträge ----------

function derive(c: StoredContract): Contract {
  const now = today();
  const pattern = fold(c.matchPattern ?? '');
  const target = Math.max(1, Math.abs(c.amount));
  const since = addMonths(now, -13);
  const matched =
    pattern.replace(/[^a-z0-9]/g, '').length < 2
      ? []
      : ledgerTxs()
          .filter(
            (t) =>
              t.bookingDate >= since &&
              t.amount > 0 === c.amount > 0 &&
              Math.abs(t.amount) * 3 >= target &&
              Math.abs(t.amount) <= target * 3 &&
              fold(`${t.counterparty ?? ''} | ${t.purpose ?? ''}`).includes(pattern)
          )
          .sort((a, b) => b.bookingDate.localeCompare(a.bookingDate));
  const yearAgo = addMonths(now, -12);
  const recent = matched.filter((t) => t.bookingDate > yearAgo);
  const last = matched[0];
  const currentAmount = last?.amount ?? c.amount;
  const ended = c.endedAt;
  const active = !ended || ended > now;
  const anchor = last ? stepDate(last.bookingDate, c.interval, 1) : c.nextDate;
  let dueDate = anchor ? nextOnOrAfter(anchor, c.interval, now) : null;
  if (dueDate && ended && dueDate >= ended) dueDate = null;

  let currentTermEnd: string | null = null;
  let cancelBy: string | null = null;
  if (c.termEnd) {
    currentTermEnd = c.termEnd;
    if (c.renewalMonths) {
      for (let n = 1; currentTermEnd < now && n < 1200; n++) currentTermEnd = addMonths(c.termEnd, c.renewalMonths * n);
    } else if (c.termEnd < now) {
      currentTermEnd = null;
    }
    if (currentTermEnd && c.noticeValue !== null && c.noticeUnit) {
      cancelBy =
        c.noticeUnit === 'months'
          ? addMonths(currentTermEnd, -c.noticeValue)
          : addDays(currentTermEnd, -(c.noticeUnit === 'weeks' ? 7 : 1) * c.noticeValue);
    }
  }
  return {
    ...c,
    lastDate: last?.bookingDate ?? null,
    lastAmount: last?.amount ?? null,
    previousAmount: matched[1] && matched[1].amount !== last.amount ? matched[1].amount : null,
    currentAmount,
    monthly: monthly(c.interval, currentAmount),
    payments: recent.length,
    paidLastYear: recent.reduce((s, t) => s + t.amount, 0),
    dueDate: active ? dueDate : null,
    currentTermEnd,
    cancelBy: active ? cancelBy : null,
    active
  };
}

const clean = (s: string | null | undefined) => (s && s.trim() ? s.trim() : null);

function saveContract(input: ContractInput, dismiss: string | null): Contract {
  const name = input.name?.trim() ?? '';
  if (!name || name.length > 80) fail('name');
  if (!input.amount || Math.abs(input.amount) > 10_000_000_000) fail('amount');
  if (input.noticeValue != null && (input.noticeValue < 0 || input.noticeValue > 730)) fail('notice');
  const existing = contracts.find((c) => c.id === input.id);
  const c: StoredContract = {
    id: existing?.id ?? id(),
    name,
    kind: input.kind ?? (input.amount > 0 ? 'income' : 'contract'),
    accountId: input.accountId || null,
    categoryId: input.categoryId || null,
    amount: input.amount,
    interval: input.interval ?? 'monthly',
    nextDate: clean(input.nextDate),
    matchPattern: clean(input.matchPattern),
    termEnd: clean(input.termEnd),
    noticeValue: input.noticeValue ?? null,
    noticeUnit: input.noticeValue != null ? (input.noticeUnit ?? 'months') : null,
    renewalMonths: input.renewalMonths || null,
    note: clean(input.note),
    endedAt: clean(input.endedAt),
    createdAt: existing?.createdAt ?? stamp()
  };
  contracts = existing ? contracts.map((x) => (x.id === c.id ? c : x)) : [...contracts, c];
  if (dismiss) dismissed.add(dismiss);
  return derive(c);
}

// ---------- Ratenkäufe ----------

function schedule(p: StoredPlan): [string, number][] {
  return Array.from({ length: p.count }, (_, i) => [
    stepDate(p.firstDate, p.interval, i),
    i === p.count - 1 && p.finalAmount ? p.finalAmount : p.installment
  ]);
}

function derivePlan(p: StoredPlan): Plan {
  const now = today();
  const s = schedule(p);
  const total = s.reduce((sum, [, a]) => sum + a, 0);
  const paidOff = p.paidOffAt && p.paidOffAt <= now;
  const paid = paidOff ? s : s.filter(([d]) => d <= now);
  const paidAmount = paid.reduce((sum, [, a]) => sum + a, 0);
  const next = paidOff ? undefined : s.find(([d]) => d > now);
  const done = !!paidOff || paid.length >= p.count;
  return {
    ...p,
    total,
    interest: p.principal !== null ? total - p.principal : null,
    paidCount: paid.length,
    paidAmount,
    remainingAmount: total - paidAmount,
    nextDate: next?.[0] ?? null,
    nextAmount: next?.[1] ?? null,
    endDate: s[s.length - 1]?.[0] ?? p.firstDate,
    done,
    monthly: done ? 0 : monthly(p.interval, p.installment)
  };
}

function planList(): Plan[] {
  return plans
    .map(derivePlan)
    .sort((a, b) => Number(a.done) - Number(b.done) || (a.nextDate ?? '9999').localeCompare(b.nextDate ?? '9999') || a.name.localeCompare(b.name));
}

function savePlan(input: PlanInput): Plan {
  const name = input.name?.trim() ?? '';
  if (!name || name.length > 80) fail('name');
  if (!input.installment || input.installment <= 0) fail('installment');
  if (!Number.isInteger(input.count) || input.count < 1 || input.count > 600) fail('count');
  if (!input.firstDate) fail('date');
  const existing = plans.find((p) => p.id === input.id);
  const p: StoredPlan = {
    id: existing?.id ?? id(),
    name,
    kind: input.kind ?? 'installment',
    provider: clean(input.provider),
    accountId: input.accountId || null,
    categoryId: input.categoryId || null,
    principal: input.principal || null,
    installment: input.installment,
    count: input.count,
    finalAmount: input.finalAmount || null,
    firstDate: input.firstDate,
    interval: input.interval ?? 'monthly',
    paidOffAt: clean(input.paidOffAt),
    note: clean(input.note),
    createdAt: existing?.createdAt ?? stamp()
  };
  plans = existing ? plans.map((x) => (x.id === p.id ? p : x)) : [...plans, p];
  return derivePlan(p);
}

// ---------- Übersicht ----------

function summary(): CommitmentsSummary {
  const now = today();
  const horizon = addDays(now, 30);
  const list = contracts.map(derive).filter((c) => c.active);
  const open = planList().filter((p) => !p.done);
  const upcoming: CommitmentsSummary['upcoming'] = [];
  for (const c of list) {
    if (!c.dueDate) continue;
    for (let n = 0; n < 60; n++) {
      const d = stepDate(c.dueDate, c.interval, n);
      if (d > horizon || (c.endedAt && d >= c.endedAt)) break;
      upcoming.push({ date: d, name: c.name, amount: c.currentAmount, source: 'contract', id: c.id });
    }
  }
  for (const p of open) {
    for (const [d, a] of schedule(p)) {
      if (d > now && d <= horizon) upcoming.push({ date: d, name: p.name, amount: -a, source: 'plan', id: p.id });
    }
  }
  upcoming.sort((a, b) => a.date.localeCompare(b.date) || a.name.localeCompare(b.name));
  const reminders = list
    .filter((c) => c.cancelBy)
    .map((c) => ({ id: c.id, name: c.name, cancelBy: c.cancelBy!, termEnd: c.currentTermEnd, daysLeft: dayNum(c.cancelBy!) - dayNum(now) }))
    .filter((r) => r.daysLeft >= 0 && r.daysLeft <= 60)
    .sort((a, b) => a.daysLeft - b.daysLeft);
  const recent = addDays(now, -60);
  const priceChanges = list
    .filter((c) => c.previousAmount !== null && c.previousAmount < 0 && c.currentAmount < c.previousAmount && c.lastDate && c.lastDate >= recent)
    .map((c) => ({ id: c.id, name: c.name, previous: c.previousAmount!, current: c.currentAmount, date: c.lastDate! }));
  return {
    fixedMonthly: list.filter((c) => c.currentAmount < 0).reduce((s, c) => s + c.monthly, 0),
    incomeMonthly: list.filter((c) => c.currentAmount > 0).reduce((s, c) => s + c.monthly, 0),
    plansMonthly: -open.reduce((s, p) => s + p.monthly, 0),
    debt: open.reduce((s, p) => s + p.remainingAmount, 0),
    contracts: list.length,
    openPlans: open.length,
    upcoming,
    reminders,
    priceChanges,
    suggestions: suggestions().length
  };
}

// ---------- Beispieldaten ----------

function seedDemo() {
  const now = today();
  const giro = ledgerTxs()[0]?.accountId ?? null;
  for (const s of detect()) {
    // Einige erkannte Zahlungen sind schon als Vertrag übernommen.
    if (/hausverwaltung|netflix|stadtwerke|gehalt|muster gmbh/.test(s.pattern)) {
      saveContract(
        {
          name: s.pattern.includes('netflix') ? 'Netflix' : s.pattern.includes('hausverwaltung') ? 'Miete' : s.pattern.includes('stadtwerke') ? 'Strom' : 'Gehalt',
          kind: s.kind,
          amount: s.amount,
          interval: s.interval,
          accountId: s.accountId,
          categoryId: s.categoryId,
          matchPattern: s.pattern.split(' ')[0]
        },
        null
      );
    }
  }
  saveContract(
    {
      name: 'Handyvertrag',
      kind: 'contract',
      amount: -2_999,
      interval: 'monthly',
      accountId: giro,
      categoryId: 'b-internet',
      nextDate: addDays(now, 9),
      termEnd: addDays(addMonths(now, 1), 24),
      noticeValue: 1,
      noticeUnit: 'months',
      renewalMonths: 12
    },
    null
  );
  saveContract(
    { name: 'Kfz-Versicherung', kind: 'insurance', amount: -41_280, interval: 'yearly', accountId: giro, categoryId: 'b-insurance', nextDate: addMonths(now, 3).slice(0, 8) + '01' },
    null
  );
  savePlan({ name: 'Waschmaschine', kind: 'bnpl', provider: 'Klarna', principal: 59_900, installment: 19_967, count: 3, finalAmount: 19_966, firstDate: addDays(addMonths(now, -1), 3), interval: 'monthly', accountId: giro, categoryId: null });
  savePlan({ name: 'Laptop', kind: 'installment', provider: 'Santander', principal: 129_900, installment: 11_490, count: 12, firstDate: addMonths(now, -5).slice(0, 8) + '15', interval: 'monthly', accountId: giro, categoryId: null });
}

if (params.get('demo')) seedDemo();

export function commitmentsMock(cmd: string, args: Record<string, any>): { handled: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'contracts_list':
      return ok(contracts.map(derive).sort((a, b) => a.name.localeCompare(b.name)));
    case 'contract_save':
      return ok(saveContract(args.input, args.dismiss ?? null));
    case 'contract_delete':
      contracts = contracts.filter((c) => c.id !== args.id);
      return ok();
    case 'recurring_suggestions':
      return ok(suggestions());
    case 'recurring_dismiss':
      dismissed.add(args.key);
      return ok();
    case 'recurring_reset': {
      const n = dismissed.size;
      dismissed.clear();
      return ok(n);
    }
    case 'plans_list':
      return ok(planList());
    case 'plan_save':
      return ok(savePlan(args.input));
    case 'plan_delete':
      plans = plans.filter((p) => p.id !== args.id);
      return ok();
    case 'commitments_summary':
      return ok(summary());
    default:
      return { handled: false };
  }
}
