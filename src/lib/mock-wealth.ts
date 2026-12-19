// Browser-Attrappe für Sparziele, Nettovermögen und den Altersvorsorge-Rechner
// (nur für die Vorschau ohne Tauri). Rechnet wie der Rust-Kern
// (src-tauri/src/ledger/goals.rs, networth.rs, retirement.rs), nur einfacher.
import { stepDate } from './commitments';
import { commitmentsMock } from './mock-commitments';
import { ledgerMock, ledgerTxs } from './mock-ledger';
import type {
  Account,
  Category,
  EntryInput,
  Goal,
  GoalEntry,
  GoalInput,
  Goals,
  GoalStatus,
  NetMonth,
  NetWorth,
  Plan,
  Retirement,
  RetirementInput,
  RetirementOutcome
} from './types';

const params = new URLSearchParams(location.search);
let seq = 1;
const id = () => `w${(seq++).toString(36)}${Math.random().toString(36).slice(2, 8)}`;
const stamp = () => new Date().toISOString();
const fail = (field: string): never => {
  throw { code: 'invalid', message: field, detail: field };
};

const pad = (n: number) => String(n).padStart(2, '0');
const iso = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const today = () => iso(new Date());
const monthIndex = (s: string) => Number(s.slice(0, 4)) * 12 + Number(s.slice(5, 7)) - 1;
const fromIndex = (i: number) => `${Math.floor(i / 12)}-${pad((i % 12) + 1)}`;
const ceilDiv = (a: number, b: number) => Math.ceil(a / b);

const unwrap = <T>(r: { handled: boolean; value?: unknown }) => r.value as T;
const accounts = () => unwrap<Account[]>(ledgerMock('accounts_list', {}));
const categories = () => unwrap<Category[]>(ledgerMock('categories_list', {}));
const plans = () => unwrap<Plan[]>(commitmentsMock('plans_list', {}));

/** Durchschnittliche Einnahmen und Ausgaben der letzten (bis zu drei) vollen Monate. */
function averages(): { income: number; expense: number; months: number } {
  const txs = ledgerTxs();
  const first = txs.map((t) => t.bookingDate).sort()[0];
  if (!first) return { income: 0, expense: 0, months: 0 };
  const cur = monthIndex(today());
  const earliest = monthIndex(first) + (Number(first.slice(8, 10)) > 5 ? 1 : 0);
  const months = [1, 2, 3].map((n) => cur - n).filter((m) => m >= earliest);
  if (!months.length) return { income: 0, expense: 0, months: 0 };
  const transfer = new Set(categories().filter((c) => c.kind === 'transfer').map((c) => c.id));
  const depots = new Set(accounts().filter((a) => a.kind === 'depot').map((a) => a.id));
  let income = 0;
  let expense = 0;
  for (const t of txs) {
    if (!months.includes(monthIndex(t.bookingDate)) || depots.has(t.accountId) || (t.categoryId && transfer.has(t.categoryId))) continue;
    if (t.amount > 0) income += t.amount;
    else expense += t.amount;
  }
  return { income: Math.trunc(income / months.length), expense: Math.trunc(expense / months.length), months: months.length };
}

// ---------- Sparziele ----------

type StoredGoal = Omit<Goal, 'saved' | 'thisMonth' | 'remaining' | 'percent' | 'monthsLeft' | 'neededMonthly' | 'projected' | 'status' | 'entries'>;
let goals: StoredGoal[] = [];
let entries: GoalEntry[] = [];

function derive(g: StoredGoal): Goal {
  const now = today();
  const list = entries.filter((e) => e.goalId === g.id).sort((a, b) => b.date.localeCompare(a.date) || b.createdAt.localeCompare(a.createdAt));
  const saved = list.reduce((s, e) => s + e.amount, 0);
  const thisMonth = list.filter((e) => e.date.startsWith(now.slice(0, 7))).reduce((s, e) => s + e.amount, 0);
  const paid = thisMonth > 0;
  const remaining = g.targetAmount !== null ? Math.max(0, g.targetAmount - saved) : null;
  const percent = g.targetAmount ? Math.floor((Math.max(0, saved) * 100) / g.targetAmount) : null;
  const target = g.targetDate ? monthIndex(g.targetDate) : null;
  const cur = monthIndex(now);
  const monthsLeft = target !== null ? Math.max(0, target - cur) + (paid ? 0 : 1) : null;
  let neededMonthly: number | null = null;
  let projected: string | null = null;
  if ((remaining ?? 0) > 0) {
    if (monthsLeft !== null) neededMonthly = ceilDiv(remaining!, Math.max(1, monthsLeft));
    if (g.monthly && g.monthly > 0) projected = fromIndex(cur + (paid ? 1 : 0) + ceilDiv(remaining!, g.monthly) - 1);
  }
  let status: GoalStatus;
  if (g.doneAt) status = 'done';
  else if (g.targetAmount !== null && remaining === 0) status = 'reached';
  else if (g.targetAmount === null) status = 'open';
  else if (projected && target !== null) status = monthIndex(projected) <= target ? 'on_track' : 'behind';
  else if (projected) status = 'on_track';
  else if (target !== null) status = 'behind';
  else status = 'open';
  return { ...g, saved, thisMonth, remaining, percent, monthsLeft, neededMonthly, projected, status, entries: list };
}

const rank = (s: GoalStatus) => (s === 'behind' ? 0 : s === 'reached' ? 2 : s === 'done' ? 3 : 1);

function goalsList(): Goals {
  const list = goals
    .map(derive)
    .sort((a, b) => Number(a.status === 'done') - Number(b.status === 'done') || Number(a.kind !== 'emergency') - Number(b.kind !== 'emergency') || rank(a.status) - rank(b.status));
  const open = list.filter((g) => !g.doneAt);
  const allocated = new Map<string, number>();
  for (const g of open) if (g.accountId) allocated.set(g.accountId, (allocated.get(g.accountId) ?? 0) + Math.max(0, g.saved));
  const avg = averages();
  const monthlyExpense = -avg.expense;
  return {
    goals: list,
    accounts: accounts()
      .filter((a) => allocated.has(a.id))
      .map((a) => ({ accountId: a.id, name: a.name, balance: a.balance, allocated: allocated.get(a.id)!, free: a.balance - allocated.get(a.id)! })),
    saved: open.reduce((s, g) => s + g.saved, 0),
    monthly: open.reduce((s, g) => s + (g.monthly ?? 0), 0),
    thisMonth: open.reduce((s, g) => s + g.thisMonth, 0),
    emergency: { monthlyExpense, monthsUsed: avg.months, suggested: monthlyExpense > 0 ? ceilDiv(monthlyExpense * 3, 10_000) * 10_000 : 0 }
  };
}

const getGoal = (gid: string) => derive(goals.find((g) => g.id === gid) ?? fail('not_found'));

function saveGoal(input: GoalInput): Goal {
  const name = input.name?.trim() ?? '';
  if (!name || name.length > 80) fail('name');
  const target = input.targetAmount || null;
  if (target !== null && target < 0) fail('target');
  if (input.kind === 'goal' && !target) fail('target');
  if (input.accountId && !accounts().some((a) => a.id === input.accountId)) fail('account');
  const fields = {
    name,
    kind: input.kind,
    targetAmount: target,
    targetDate: input.targetDate || null,
    monthly: input.monthly || null,
    accountId: input.accountId || null,
    note: input.note?.trim() || null
  };
  if (input.id) {
    const g = goals.find((x) => x.id === input.id) ?? fail('not_found');
    Object.assign(g!, fields, { doneAt: input.done ? (g!.doneAt ?? today()) : null });
    return getGoal(g!.id);
  }
  const g: StoredGoal = { id: id(), ...fields, doneAt: input.done ? today() : null, createdAt: stamp() };
  goals.push(g);
  if (input.initial) entries.push({ id: id(), goalId: g.id, date: today(), amount: input.initial, note: null, createdAt: stamp() });
  return getGoal(g.id);
}

function saveEntry(input: EntryInput): Goal {
  const g = getGoal(input.goalId);
  if (!input.amount) fail('amount');
  if (!/^\d{4}-\d{2}-\d{2}$/.test(input.date)) fail('date');
  const previous = input.id ? (g.entries.find((e) => e.id === input.id)?.amount ?? fail('not_found')) : 0;
  if (g.saved - previous + input.amount < 0) fail('withdrawal');
  if (input.id) {
    Object.assign(entries.find((e) => e.id === input.id)!, { date: input.date, amount: input.amount, note: input.note?.trim() || null });
  } else {
    entries.push({ id: id(), goalId: g.id, date: input.date, amount: input.amount, note: input.note?.trim() || null, createdAt: stamp() });
  }
  return getGoal(g.id);
}

function deleteEntry(eid: string): Goal {
  const e = entries.find((x) => x.id === eid) ?? fail('not_found');
  const g = getGoal(e!.goalId);
  if (g.saved - e!.amount < 0) fail('withdrawal');
  entries = entries.filter((x) => x.id !== eid);
  return getGoal(g.id);
}

// ---------- Nettovermögen ----------

/** Gemerkte Depotwerte: Konto → Monat → Stand */
const snapshots = new Map<string, Map<string, number>>();

function netWorth(): NetWorth {
  const now = today();
  const list = accounts().filter((a) => !a.archived);
  for (const a of list.filter((a) => a.kind === 'depot')) {
    if (!snapshots.has(a.id)) snapshots.set(a.id, new Map());
    snapshots.get(a.id)!.set(now.slice(0, 7), a.balance);
  }
  const ids = new Set(list.map((a) => a.id));
  const txs = ledgerTxs().filter((t) => ids.has(t.accountId));
  const cur = monthIndex(now);
  const firstMonths = [...txs.map((t) => monthIndex(t.bookingDate)), ...[...snapshots.values()].flatMap((m) => [...m.keys()].map(monthIndex))];
  const first = Math.max(cur - 119, Math.min(cur, ...firstMonths));
  const keys = Array.from({ length: cur - first + 1 }, (_, i) => fromIndex(first + i));
  const history: NetMonth[] = keys.map((month) => ({ month, assets: 0, debts: 0, net: 0 }));
  for (const a of list) {
    let balance = a.balance;
    for (let i = keys.length - 1; i >= 0; i--) {
      if (i + 1 < keys.length) {
        balance -= txs.filter((t) => t.accountId === a.id && t.bookingDate.startsWith(keys[i + 1])).reduce((s, t) => s + t.amount, 0);
        const snap = snapshots.get(a.id)?.get(keys[i]);
        if (a.kind === 'depot' && snap !== undefined) balance = snap;
      }
      if (balance >= 0) history[i].assets += balance;
      else history[i].debts -= balance;
    }
  }
  const allPlans = plans();
  keys.forEach((k, i) => {
    const end = i === keys.length - 1 ? now : `${k}-31`;
    for (const p of allPlans) {
      if (monthIndex(p.firstDate) > monthIndex(k)) continue;
      if (p.paidOffAt && p.paidOffAt <= end) continue;
      let open = 0;
      for (let n = 0; n < p.count; n++) {
        const d = stepDate(p.firstDate, p.interval, n);
        if (d > end) open += n === p.count - 1 ? (p.finalAmount ?? p.installment) : p.installment;
      }
      history[i].debts += open;
    }
  });
  for (const h of history) h.net = h.assets - h.debts;
  const last = history.at(-1)!;
  const back = (n: number) => (history.length > n ? last.net - history[history.length - 1 - n].net : null);
  return {
    today: now,
    assets: last.assets,
    debts: last.debts,
    net: last.net,
    accounts: list.map((a) => ({ accountId: a.id, name: a.name, kind: a.kind, balance: a.balance })),
    plans: allPlans.filter((p) => p.remainingAmount > 0).map((p) => ({ planId: p.id, name: p.name, remaining: p.remainingAmount })),
    history,
    changeMonth: back(1),
    changeYear: back(12)
  };
}

// ---------- Altersvorsorge ----------

const defaults: RetirementInput = {
  birthYear: null,
  retirementAge: 67,
  untilAge: 90,
  desired: 0,
  pension: 0,
  other: 0,
  assets: null,
  saving: 0,
  returnRate: 5,
  inflation: 2
};
let retirementInput: RetirementInput = { ...defaults };

export function computeRetirement(i: RetirementInput, assets: number, year: number): RetirementOutcome | null {
  if (i.birthYear === null) return null;
  const age = year - i.birthYear;
  const start = Math.max(i.retirementAge, age);
  const years = start - age;
  const payoutYears = Math.max(0, i.untilAge - start);
  const real = (1 + i.returnRate / 100) / (1 + i.inflation / 100) - 1;
  const rm = (1 + real) ** (1 / 12) - 1;
  const m = years * 12;
  const n = payoutYears * 12;
  const fv = (k: number) => (Math.abs(rm) < 1e-12 ? k : ((1 + rm) ** k - 1) / rm);
  const pv = (k: number) => (Math.abs(rm) < 1e-12 ? k : (1 - (1 + rm) ** -k) / rm);
  const growth = (1 + rm) ** m;
  const gap = Math.max(0, i.desired - i.pension - i.other);
  const needed = gap * pv(n);
  const projected = assets * growth + i.saving * fv(m);
  const neededSaving = m > 0 ? Math.max(0, (needed - assets * growth) / fv(m)) : null;
  const series: RetirementOutcome['series'] = [];
  let mine = assets;
  let target = assets;
  let lastsUntil: number | null = null;
  for (let k = 0; k <= m + n; k++) {
    if (k % 12 === 0) series.push({ age: age + k / 12, capital: Math.round(Math.max(0, mine)), needed: Math.round(Math.max(0, target)) });
    if (k === m + n) break;
    if (k < m) {
      mine = mine * (1 + rm) + i.saving;
      target = target * (1 + rm) + (neededSaving ?? 0);
    } else {
      mine = Math.max(0, mine * (1 + rm) - gap);
      target = Math.max(0, target * (1 + rm) - gap);
      if (gap > 0 && mine <= 0 && k + 1 < m + n && lastsUntil === null) lastsUntil = age + Math.floor(k / 12);
    }
  }
  return {
    age,
    years,
    payoutYears,
    realRate: Math.round(real * 10_000) / 100,
    gap,
    neededCapital: Math.round(needed),
    neededCapitalNominal: Math.round(needed * (1 + i.inflation / 100) ** years),
    projectedCapital: Math.round(projected),
    shortfall: Math.round(needed - projected),
    neededSaving: neededSaving === null ? null : Math.round(neededSaving),
    possiblePayout: n > 0 ? Math.round(projected / pv(n)) : 0,
    lastsUntil,
    series
  };
}

function retirement(): Retirement {
  const depots = accounts()
    .filter((a) => a.kind === 'depot' && !a.archived)
    .reduce((s, a) => s + a.balance, 0);
  const assets = Math.max(0, retirementInput.assets ?? depots);
  const outcome = computeRetirement(retirementInput, assets, new Date().getFullYear());
  return { input: { ...retirementInput }, configured: outcome !== null, depots, income: averages().income, assets, outcome };
}

function saveRetirement(input: RetirementInput): Retirement {
  const year = new Date().getFullYear();
  if (input.birthYear !== null) {
    if (input.birthYear < year - 100 || input.birthYear > year - 15) fail('birth_year');
    if (input.retirementAge < 50 || input.retirementAge > 80) fail('retirement_age');
    if (input.untilAge <= Math.max(input.retirementAge, year - input.birthYear) || input.untilAge > 110) fail('until_age');
    if ([input.desired, input.pension, input.other, input.saving, input.assets ?? 0].some((v) => v < 0)) fail('amount');
    if (!(input.returnRate >= -5 && input.returnRate <= 15 && input.inflation >= -2 && input.inflation <= 10)) fail('rate');
  }
  retirementInput = { ...defaults, ...input };
  return retirement();
}

// ---------- Beispieldaten ----------

if (params.get('demo')) {
  const now = new Date();
  const day = (monthOffset: number, d: number) => iso(new Date(now.getFullYear(), now.getMonth() + monthOffset, Math.min(d, monthOffset === 0 ? now.getDate() : d)));
  const inMonths = (n: number) => iso(new Date(now.getFullYear(), now.getMonth() + n + 1, 0));
  const savings = accounts().find((a) => a.kind === 'savings')?.id ?? null;
  const add = (g: Omit<StoredGoal, 'id' | 'createdAt' | 'doneAt' | 'note'>, list: [number, number, number][]) => {
    const stored: StoredGoal = { ...g, id: id(), note: null, doneAt: null, createdAt: stamp() };
    goals.push(stored);
    for (const [m, d, amount] of list) entries.push({ id: id(), goalId: stored.id, date: day(m, d), amount, note: null, createdAt: stamp() });
  };
  add({ name: 'Notgroschen', kind: 'emergency', targetAmount: 750_000, targetDate: null, monthly: 25_000, accountId: savings }, [
    [-3, 15, 500_000],
    [-2, 15, 25_000],
    [-1, 15, 25_000],
    [0, 15, 25_000]
  ]);
  add({ name: 'Urlaub Portugal', kind: 'goal', targetAmount: 180_000, targetDate: inMonths(6), monthly: 20_000, accountId: savings }, [
    [-2, 15, 40_000],
    [-1, 15, 20_000],
    [0, 15, 20_000]
  ]);
  add({ name: 'Neues Fahrrad', kind: 'goal', targetAmount: 120_000, targetDate: inMonths(3), monthly: 15_000, accountId: savings }, [
    [-2, 15, 15_000],
    [-1, 15, 15_000]
  ]);
  add({ name: 'Auto-Rücklage', kind: 'reserve', targetAmount: null, targetDate: null, monthly: 10_000, accountId: savings }, [
    [-3, 15, 60_000],
    [-2, 15, 10_000],
    [-1, 15, 10_000],
    [-1, 22, -18_900],
    [0, 15, 10_000]
  ]);
  // Depotwerte der letzten zwölf Monate, damit der Verlauf etwas zeigt
  const depot = accounts().find((a) => a.kind === 'depot');
  if (depot) {
    const values = [968_000, 1_002_500, 985_300, 1_031_800, 1_064_200, 1_049_900, 1_098_700, 1_121_400, 1_108_000, 1_163_500, 1_192_300, 1_218_600];
    const cur = monthIndex(today());
    snapshots.set(depot.id, new Map(values.map((v, i) => [fromIndex(cur - 12 + i), v])));
  }
  retirementInput = { ...defaults, birthYear: now.getFullYear() - 34, desired: 260_000, pension: 145_000, other: 0, saving: 20_000 };
}

export function wealthMock(cmd: string, args: Record<string, any>): { handled: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'goals_list':
      return ok(goalsList());
    case 'goal_save':
      return ok(saveGoal(args.input));
    case 'goal_delete':
      goals = goals.filter((g) => g.id !== args.id);
      entries = entries.filter((e) => e.goalId !== args.id);
      return ok();
    case 'goal_entry_save':
      return ok(saveEntry(args.input));
    case 'goal_entry_delete':
      return ok(deleteEntry(args.id));
    case 'net_worth':
      return ok(netWorth());
    case 'retirement_get':
      return ok(retirement());
    case 'retirement_save':
      return ok(saveRetirement(args.input));
    default:
      return { handled: false };
  }
}
