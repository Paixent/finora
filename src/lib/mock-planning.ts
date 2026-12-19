// Browser-Attrappe für Budgets, Prognose und Hinweise (nur für die Vorschau ohne
// Tauri). Rechnet vereinfacht wie der Rust-Kern (src-tauri/src/ledger/budgets.rs,
// forecast.rs, alerts.rs).
import { stepDate } from './commitments';
import { commitmentsMock } from './mock-commitments';
import { ledgerMock, ledgerTxs } from './mock-ledger';
import type {
  Account,
  Alert,
  Budget,
  BudgetInput,
  BudgetSuggestion,
  Category,
  CommitmentsSummary,
  Contract,
  Forecast,
  ForecastBasis,
  ForecastMonth,
  Plan,
  Scenario
} from './types';

const params = new URLSearchParams(location.search);
let seq = 1;
const id = () => `p${(seq++).toString(36)}${Math.random().toString(36).slice(2, 8)}`;
const fail = (field: string): never => {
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
/** Erster Tag des Monats `month` + `n` Monate */
const monthStart = (month: string, n = 0) => {
  const [y, m] = month.split('-').map(Number);
  const d = new Date(y, m - 1 + n, 1);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-01`;
};
const monthEnd = (start: string) => addDays(monthStart(start.slice(0, 7), 1), -1);

const unwrap = <T>(r: { handled: boolean; value?: unknown }) => r.value as T;
const categories = () => unwrap<Category[]>(ledgerMock('categories_list', {}));
const accounts = () => unwrap<Account[]>(ledgerMock('accounts_list', {}));
const contracts = () => unwrap<Contract[]>(commitmentsMock('contracts_list', {})).filter((c) => c.active);
const openPlans = () => unwrap<Plan[]>(commitmentsMock('plans_list', {})).filter((p) => !p.done);
const summary = () => unwrap<CommitmentsSummary>(commitmentsMock('commitments_summary', {}));

const kindOf = (cats: Category[], cid: string | null) => cats.find((c) => c.id === cid)?.kind ?? null;

/** Volle Monate (neueste zuerst, höchstens drei) vor dem Monat von `day`. */
function fullMonths(day: string): string[] {
  const first = ledgerTxs()
    .map((t) => t.bookingDate)
    .sort()[0];
  if (!first) return [];
  const earliest = addDays(first, -4);
  const out: string[] = [];
  for (let n = 1; n <= 3; n++) {
    const m = monthStart(day.slice(0, 7), -n);
    if (m >= earliest) out.push(m.slice(0, 7));
  }
  return out;
}

// ---------- Budgets ----------

interface StoredBudget {
  id: string;
  categoryId: string;
  amount: number;
}
let budgets: StoredBudget[] = [];

function spentByCategory(from: string, to: string): Map<string, number> {
  const cats = categories();
  const out = new Map<string, number>();
  for (const t of ledgerTxs()) {
    if (t.bookingDate < from || t.bookingDate >= to || !t.categoryId) continue;
    const c = cats.find((x) => x.id === t.categoryId);
    if (!c || c.kind !== 'expense') continue;
    out.set(c.id, (out.get(c.id) ?? 0) - t.amount);
    if (c.parentId) out.set(c.parentId, (out.get(c.parentId) ?? 0) - t.amount);
  }
  return out;
}

function averages(start: string): Map<string, number> {
  const months = fullMonths(start);
  if (!months.length) return new Map();
  const sums = spentByCategory(`${months.at(-1)}-01`, start);
  for (const [k, v] of sums) sums.set(k, Math.floor(Math.max(0, v) / months.length));
  return sums;
}

function budgetList(month: string): Budget[] {
  if (!/^\d{4}-\d{2}$/.test(month)) fail('month');
  const start = `${month}-01`;
  const end = monthStart(month, 1);
  const spent = spentByCategory(start, end);
  const avg = averages(start);
  const now = today();
  const days = dayNum(end) - dayNum(start);
  const elapsed = now >= end ? 100 : now < start ? 0 : Math.floor(((dayNum(now) - dayNum(start) + 1) * 100) / days);
  const alive = new Set(categories().map((c) => c.id));
  return budgets
    .filter((b) => alive.has(b.categoryId))
    .map((b) => {
      const s = Math.max(0, spent.get(b.categoryId) ?? 0);
      const percent = Math.floor((s * 100 + b.amount / 2) / b.amount);
      const status = s > b.amount ? 'over' : percent >= 80 ? 'warn' : 'ok';
      return { ...b, spent: s, percent, status, average: avg.get(b.categoryId) ?? 0, elapsed } satisfies Budget;
    });
}

function budgetSuggestions(): BudgetSuggestion[] {
  const avg = averages(monthStart(today().slice(0, 7)));
  return categories()
    .filter((c) => !c.parentId && c.kind === 'expense' && !budgets.some((b) => b.categoryId === c.id))
    .map((c) => ({ categoryId: c.id, average: avg.get(c.id) ?? 0, amount: Math.ceil((avg.get(c.id) ?? 0) / 1_000) * 1_000 }))
    .filter((s) => s.average >= 1_000)
    .sort((a, b) => b.average - a.average);
}

function saveBudget(input: BudgetInput): Budget {
  if (!(input.amount >= 1 && input.amount <= 100_000_000_00)) fail('amount');
  if (kindOf(categories(), input.categoryId) !== 'expense') fail('category');
  const existing = budgets.find((b) => b.id === input.id) ?? budgets.find((b) => b.categoryId === input.categoryId);
  const b = existing ?? { id: id(), categoryId: input.categoryId, amount: input.amount };
  Object.assign(b, { categoryId: input.categoryId, amount: input.amount });
  budgets = [...budgets.filter((x) => x.id !== b.id && x.categoryId !== b.categoryId), b];
  return budgetList(today().slice(0, 7)).find((x) => x.id === b.id)!;
}

// ---------- Prognose ----------

function contractDates(c: Contract, from: string, to: string): string[] {
  if (!c.dueDate) return [];
  const out: string[] = [];
  for (let n = 0; n < 400; n++) {
    const d = stepDate(c.dueDate, c.interval, n);
    if (d > to || (c.endedAt && d >= c.endedAt)) break;
    if (d >= from) out.push(d);
  }
  return out;
}

function planDates(p: Plan, from: string, to: string, now: string): [string, number][] {
  const out: [string, number][] = [];
  for (let n = 0; n < p.count; n++) {
    const d = stepDate(p.firstDate, p.interval, n);
    const amount = n === p.count - 1 ? (p.finalAmount ?? p.installment) : p.installment;
    if (d > now && d >= from && d <= to) out.push([d, amount]);
  }
  return out;
}

function basis(): ForecastBasis {
  const cats = categories();
  const balance = accounts()
    .filter((a) => !a.archived && a.kind !== 'depot')
    .reduce((s, a) => s + a.balance, 0);
  const months = fullMonths(today());
  let income = 0;
  let expense = 0;
  if (months.length) {
    const from = `${months.at(-1)}-01`;
    const to = monthStart(today().slice(0, 7));
    for (const t of ledgerTxs()) {
      if (t.bookingDate < from || t.bookingDate >= to || kindOf(cats, t.categoryId) === 'transfer') continue;
      if (t.amount > 0) income += t.amount;
      else expense += t.amount;
    }
  }
  const n = Math.max(1, months.length);
  const list = contracts();
  const fixedIncome = list.filter((c) => c.currentAmount > 0).reduce((s, c) => s + c.monthly, 0);
  const fixedExpense = list.filter((c) => c.currentAmount < 0).reduce((s, c) => s + c.monthly, 0);
  const plans = -openPlans().reduce((s, p) => s + p.monthly, 0);
  const avgIncome = Math.round(income / n);
  const avgExpense = Math.round(expense / n);
  return {
    balance,
    monthsUsed: months.length,
    avgIncome,
    avgExpense,
    fixedIncome,
    fixedExpense,
    plans,
    variableIncome: months.length ? Math.max(0, avgIncome - fixedIncome) : 0,
    variableExpense: months.length ? Math.min(0, avgExpense - fixedExpense - plans) : 0
  };
}

function forecast(count: number, scenarios: Scenario[]): Forecast {
  for (const s of scenarios) {
    if (s.label.length > 80) fail('name');
    if (Math.abs(s.amount) > 10_000_000_000) fail('amount');
    if (!/^\d{4}-\d{2}$/.test(s.start)) fail('month');
    if (s.months !== null && (s.months < 1 || s.months > 600)) fail('count');
  }
  const now = today();
  const b = basis();
  const list = contracts();
  const plans = openPlans();
  let balance = b.balance;
  let base = b.balance;
  const months: ForecastMonth[] = [];
  for (let i = 0; i < Math.min(24, Math.max(1, count)); i++) {
    const start = monthStart(now.slice(0, 7), i);
    const end = monthEnd(start);
    const from = i === 0 ? now : start;
    const m: ForecastMonth = { month: start.slice(0, 7), fixedIncome: 0, fixedExpense: 0, plans: 0, variableIncome: 0, variableExpense: 0, scenarios: 0, net: 0, balance: 0, baseBalance: 0 };
    for (const c of list) {
      const total = c.currentAmount * contractDates(c, from, end).length;
      if (c.currentAmount > 0) m.fixedIncome += total;
      else m.fixedExpense += total;
    }
    for (const p of plans) m.plans -= planDates(p, from, end, now).reduce((s, [, a]) => s + a, 0);
    const days = dayNum(end) - dayNum(start) + 1;
    const left = i === 0 ? dayNum(end) - dayNum(now) : days;
    m.variableIncome = Math.trunc((b.variableIncome * left) / days);
    m.variableExpense = Math.trunc((b.variableExpense * left) / days);
    m.scenarios = scenarios
      .filter((s) => start >= `${s.start}-01` && (s.months === null || start < monthStart(s.start, s.months)))
      .reduce((sum, s) => sum + s.amount, 0);
    const without = m.fixedIncome + m.fixedExpense + m.plans + m.variableIncome + m.variableExpense;
    m.net = without + m.scenarios;
    balance += m.net;
    base += without;
    m.balance = balance;
    m.baseBalance = base;
    months.push(m);
  }
  return { today: now, basis: b, months };
}

// ---------- Hinweise ----------

const dismissed = new Set<string>();

const fold = (s: string) =>
  s
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/ß/g, 'ss')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
const nameKey = (s: string | null) =>
  fold(s ?? '')
    .split(' ')
    .map((w) => w.replace(/[0-9]/g, ''))
    .filter((w) => /[a-z]/.test(w))
    .join(' ');

function overdraft(): Alert[] {
  const now = today();
  const horizon = addDays(now, 30);
  const giros = accounts().filter((a) => a.kind === 'giro' && !a.archived);
  if (!giros.length) return [];
  const main = giros.slice().sort((a, b) => b.transactionCount - a.transactionCount)[0];
  const out: Alert[] = [];
  for (const a of giros) {
    const flows: [string, number][] = [];
    for (const c of contracts()) {
      if ((c.accountId ?? main.id) !== a.id) continue;
      for (const d of contractDates(c, now, horizon)) flows.push([d, c.currentAmount]);
    }
    for (const p of openPlans()) {
      if ((p.accountId ?? main.id) !== a.id) continue;
      for (const [d, amount] of planDates(p, now, horizon, now)) flows.push([d, -amount]);
    }
    flows.sort((x, y) => x[0].localeCompare(y[0]));
    let bal = a.balance;
    let lowest = a.balance;
    let date = now;
    for (const [d, v] of flows) {
      bal += v;
      if (bal < lowest) [lowest, date] = [bal, d];
    }
    if (lowest >= 0) continue;
    const beyond = !a.overdraftLimit || lowest < -a.overdraftLimit;
    out.push({ key: `overdraft|${a.id}|${date}`, kind: 'overdraft', level: beyond ? 'danger' : 'warn', date, name: a.name, amount: lowest, other: a.overdraftLimit, ids: [a.id] });
  }
  return out;
}

function unusualAndDuplicates(): Alert[] {
  const cats = categories();
  const now = today();
  const recent = addDays(now, -30);
  const patterns = contracts()
    .map((c) => (c.matchPattern ? fold(c.matchPattern) : ''))
    .filter(Boolean);
  const expenses = ledgerTxs().filter((t) => t.amount < 0 && kindOf(cats, t.categoryId) !== 'transfer');
  const out: Alert[] = [];
  for (const t of expenses) {
    if (t.bookingDate < recent) continue;
    const key = nameKey(t.counterparty);
    if (!key || patterns.some((p) => fold(`${t.counterparty} ${t.purpose}`).includes(p))) continue;
    const samples = expenses
      .filter((x) => x.id !== t.id && nameKey(x.counterparty) === key && x.bookingDate < t.bookingDate && x.bookingDate >= addDays(t.bookingDate, -183))
      .map((x) => -x.amount)
      .sort((a, b) => a - b);
    if (samples.length < 3) continue;
    const usual = samples[Math.floor(samples.length / 2)];
    if (-t.amount >= usual * 2 && -t.amount - usual >= 2_000) {
      out.push({ key: `unusual|${t.id}`, kind: 'unusual', level: 'warn', date: t.bookingDate, name: t.counterparty ?? '', amount: t.amount, other: -usual, ids: [t.id] });
    }
  }
  const list = expenses.filter((t) => t.bookingDate >= recent && t.amount <= -500).sort((a, b) => a.bookingDate.localeCompare(b.bookingDate));
  for (let i = 0; i < list.length; i++) {
    for (let j = i + 1; j < list.length; j++) {
      const [a, b] = [list[i], list[j]];
      if (dayNum(b.bookingDate) - dayNum(a.bookingDate) > 3) break;
      if (a.accountId === b.accountId && a.amount === b.amount && nameKey(a.counterparty) === nameKey(b.counterparty)) {
        out.push({ key: `duplicate|${a.id}|${b.id}`, kind: 'duplicate', level: 'warn', date: b.bookingDate, name: b.counterparty ?? '', amount: b.amount, other: null, ids: [a.id, b.id] });
      }
    }
  }
  return out;
}

function alerts(): Alert[] {
  const now = today();
  const s = summary();
  const out: Alert[] = [...overdraft()];
  for (const b of budgetList(now.slice(0, 7))) {
    if (b.status === 'ok') continue;
    out.push({ key: `budget|${b.categoryId}|${now.slice(0, 7)}|${b.status}`, kind: 'budget', level: b.status === 'over' ? 'danger' : 'warn', date: now, name: b.categoryId, amount: b.spent, other: b.amount, ids: [b.id] });
  }
  for (const r of s.reminders) {
    out.push({ key: `cancel|${r.id}|${r.cancelBy}`, kind: 'cancel', level: r.daysLeft <= 14 ? 'danger' : 'warn', date: r.cancelBy, name: r.name, amount: r.daysLeft, other: null, ids: [r.id] });
  }
  for (const p of s.priceChanges) {
    out.push({ key: `price|${p.id}|${p.date}`, kind: 'price', level: 'info', date: p.date, name: p.name, amount: p.current, other: p.previous, ids: [p.id] });
  }
  out.push(...unusualAndDuplicates());
  const order = { danger: 0, warn: 1, info: 2 };
  return out.filter((a) => !dismissed.has(a.key)).sort((a, b) => order[a.level] - order[b.level] || b.date.localeCompare(a.date));
}

// ---------- Beispieldaten ----------

if (params.get('demo')) {
  // Essen knapp, Mobilität drüber, Shopping im Rahmen
  budgets = [
    { id: id(), categoryId: 'b-food', amount: 45_000 },
    { id: id(), categoryId: 'b-mobility', amount: 4_000 },
    { id: id(), categoryId: 'b-shopping', amount: 20_000 }
  ];
}

export function planningMock(cmd: string, args: Record<string, any>): { handled: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'budgets_list':
      return ok(budgetList(args.month));
    case 'budget_suggestions':
      return ok(budgetSuggestions());
    case 'budget_save':
      return ok(saveBudget(args.input));
    case 'budget_delete':
      budgets = budgets.filter((b) => b.id !== args.id);
      return ok();
    case 'forecast':
      return ok(forecast(args.months, args.scenarios ?? []));
    case 'alerts_list':
      return ok(alerts());
    case 'alert_dismiss':
      dismissed.add(args.key);
      return ok();
    case 'alerts_reset': {
      const n = dismissed.size;
      dismissed.clear();
      return ok(n);
    }
    default:
      return { handled: false };
  }
}
