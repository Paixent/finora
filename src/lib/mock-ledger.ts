// Nur für die Entwicklung im Browser: Konten, Buchungen, Kategorien, Regeln und Import
// im Speicher. Mit ?demo=1 gibt es Beispieldaten für drei Monate.
import defaults from './ledger/defaults.json';
import type {
  Account,
  AccountInput,
  Category,
  CategoryKind,
  ImportPreview,
  ImportRecord,
  Mapping,
  PreviewRow,
  Rule,
  RuleInput,
  Transaction,
  TxFilter,
  TxInput
} from './types';

type Defaults = {
  categories: { key: string; kind: CategoryKind; color: string; children?: string[] }[];
  rules: { category: string; field: Rule['field']; op: Rule['operator']; pattern: string; direction?: 'in' | 'out' }[];
};

const params = new URLSearchParams(location.search);
const stamp = () => new Date().toISOString();
let seq = 1;
const id = () => `m${(seq++).toString(36)}${Math.random().toString(36).slice(2, 8)}`;
const fail = (code: string, detail: string | null = null) => {
  throw { code, message: code, detail };
};

const fold = (s: string) =>
  s
    .toLowerCase()
    .replace(/ä/g, 'ae')
    .replace(/ö/g, 'oe')
    .replace(/ü/g, 'ue')
    .replace(/ß/g, 'ss')
    .replace(/\s+/g, ' ')
    .trim();

// ---------- Kategorien und Regeln aus den Standardwerten ----------

const d = defaults as unknown as Defaults;
let categories: Omit<Category, 'transactionCount' | 'ruleCount'>[] = [];
d.categories.forEach((c, i) => {
  categories.push({ id: `b-${c.key}`, parentId: null, builtinKey: c.key, name: null, kind: c.kind, color: c.color, sortOrder: i * 100 });
  (c.children ?? []).forEach((k, j) =>
    categories.push({ id: `b-${k}`, parentId: `b-${c.key}`, builtinKey: k, name: null, kind: c.kind, color: null, sortOrder: i * 100 + j + 1 })
  );
});

let rules: Rule[] = d.rules.map((r, i) => ({
  id: `b-rule-${i}`,
  categoryId: `b-${r.category}`,
  field: r.field,
  operator: r.op,
  pattern: r.pattern,
  direction: r.direction ?? null,
  amountMin: null,
  amountMax: null,
  priority: 0,
  enabled: true,
  builtin: true,
  createdAt: stamp()
}));

let accounts: Omit<Account, 'balance' | 'transactionCount' | 'lastBooking'>[] = [];
let txs: Transaction[] = [];
let imports: ImportRecord[] = [];
let pending: { preview: ImportPreview; rows: PreviewRow[] } | null = null;

// ---------- Regeln anwenden ----------

function matches(r: Rule, t: Pick<Transaction, 'amount' | 'counterparty' | 'purpose' | 'counterpartyIban' | 'bookingText'>): boolean {
  if (!r.enabled) return false;
  if (r.direction === 'in' && t.amount <= 0) return false;
  if (r.direction === 'out' && t.amount >= 0) return false;
  const abs = Math.abs(t.amount);
  if (r.amountMin != null && abs < r.amountMin) return false;
  if (r.amountMax != null && abs > r.amountMax) return false;
  const p = fold(r.pattern);
  const fields =
    r.field === 'counterparty'
      ? [t.counterparty]
      : r.field === 'purpose'
        ? [t.purpose]
        : r.field === 'iban'
          ? [t.counterpartyIban]
          : [t.counterparty, t.purpose, t.bookingText];
  return fields.some((f) => {
    if (!f) return false;
    const v = r.field === 'iban' ? f.replace(/\s/g, '').toLowerCase() : fold(f);
    const q = r.field === 'iban' ? p.replace(/\s/g, '') : p;
    return r.operator === 'equals' ? v === q : r.operator === 'starts_with' ? v.startsWith(q) : v.includes(q);
  });
}

function ruleFor(t: Parameters<typeof matches>[1]): Rule | undefined {
  const order = [...rules].sort((a, b) => Number(a.builtin) - Number(b.builtin) || b.priority - a.priority || b.pattern.length - a.pattern.length);
  return order.find((r) => matches(r, t));
}

function applyRules(): number {
  // Wie im Rust-Kern: Überweisungen zwischen eigenen Konten sind Umbuchungen.
  const own = new Set(accounts.map((a) => a.iban).filter(Boolean));
  let changed = 0;
  for (const t of txs) {
    if (t.categorySource === 'manual' || t.categorySource === 'ai') continue;
    const transfer = !!t.counterpartyIban && own.has(t.counterpartyIban);
    const r = transfer ? undefined : ruleFor(t);
    const cat = transfer ? 'b-transfer' : (r?.categoryId ?? null);
    if (cat !== t.categoryId) {
      t.categoryId = cat;
      t.categorySource = cat ? 'rule' : null;
      t.ruleId = r?.id ?? null;
      changed++;
    }
  }
  return changed;
}

// ---------- Beispieldaten ----------

function tx(accountId: string, date: string, amount: number, counterparty: string, purpose: string, extra: Partial<Transaction> = {}): Transaction {
  return {
    id: id(),
    accountId,
    bookingDate: date,
    valueDate: date,
    amount,
    currency: 'EUR',
    counterparty,
    counterpartyIban: null,
    counterpartyBic: null,
    purpose,
    bookingText: amount > 0 ? 'GUTSCHRIFT' : 'FOLGELASTSCHRIFT',
    creditorId: null,
    mandateRef: null,
    endToEndRef: null,
    categoryId: null,
    categorySource: null,
    ruleId: null,
    note: null,
    source: 'csv',
    importId: null,
    createdAt: stamp(),
    updatedAt: stamp(),
    ...extra
  };
}

function seedDemo() {
  const giro = { id: id(), name: 'Sparkasse Girokonto', kind: 'giro' as const, institution: 'Sparkasse', iban: 'DE89370400440532013000', currency: 'EUR', openingBalance: 184_250, overdraftLimit: 150_000, color: null, archived: false, createdAt: stamp() };
  const tagesgeld = { id: id(), name: 'Tagesgeld', kind: 'savings' as const, institution: 'Trade Republic', iban: 'DE02120300000000202051', currency: 'EUR', openingBalance: 850_000, overdraftLimit: null, color: null, archived: false, createdAt: stamp() };
  const bar = { id: id(), name: 'Bargeld', kind: 'cash' as const, institution: null, iban: null, currency: 'EUR', openingBalance: 6_000, overdraftLimit: null, color: null, archived: false, createdAt: stamp() };
  const depot = { id: id(), name: 'ETF-Depot', kind: 'depot' as const, institution: 'Trade Republic', iban: null, currency: 'EUR', openingBalance: 1_245_000, overdraftLimit: null, color: null, archived: false, createdAt: stamp() };
  accounts = [giro, tagesgeld, bar, depot];
  const today = new Date();
  const day = (monthOffset: number, d: number) => {
    const x = new Date(today.getFullYear(), today.getMonth() + monthOffset, d);
    const p = (n: number) => String(n).padStart(2, '0');
    return `${x.getFullYear()}-${p(x.getMonth() + 1)}-${p(x.getDate())}`;
  };
  const maxDay = today.getDate();
  for (const m of [-2, -1, 0]) {
    const add = (d: number, ...rest: Parameters<typeof tx> extends [string, string, ...infer R] ? R : never) => {
      if (m === 0 && d > maxDay) return;
      txs.push(tx(giro.id, day(m, d), ...rest));
    };
    // Einkäufe schwanken von Monat zu Monat, feste Kosten nicht.
    const vary = (cents: number) => Math.round(cents * (m === -2 ? 0.62 : m === -1 ? 1.38 : 1));
    add(1, 248_312 + m * 1000, 'Muster GmbH', `Gehalt ${m === 0 ? 'Dezember' : m === -1 ? 'November' : 'Oktober'}`, { bookingText: 'LOHN GEHALT' });
    add(1, -89_000, 'Hausverwaltung Becker', 'Miete Wohnung 2. OG links', { bookingText: 'DAUERAUFTRAG' });
    add(2, -12_900, 'Stadtwerke Musterstadt', 'Abschlag Strom Vertragskonto 4711');
    add(3, -3_999, 'Telekom Deutschland GmbH', 'Festnetz/Internet Rechnung');
    add(4, vary(-6_342), 'REWE Markt GmbH', 'REWE SAGT DANKE 4711', { bookingText: 'KARTENZAHLUNG' });
    add(5, m === 0 ? -1_999 : -1_799, 'Netflix International B.V.', 'Netflix Abo', { bookingText: 'LASTSCHRIFT' });
    add(6, vary(-4_210), 'ARAL Station 123', 'ARAL Tankstelle', { bookingText: 'KARTENZAHLUNG' });
    add(7, vary(-2_385), 'dm-drogerie markt', 'dm Filiale 1234', { bookingText: 'KARTENZAHLUNG' });
    add(8, -5_000, 'Geldautomat Sparkasse', 'Bargeldauszahlung', { bookingText: 'BARGELDAUSZAHLUNG' });
    add(9, vary(-2_480), 'Lieferando.de', 'Bestellung 98765', { bookingText: 'LASTSCHRIFT' });
    add(11, vary(-8_754), 'EDEKA Center', 'EDEKA SAGT DANKE', { bookingText: 'KARTENZAHLUNG' });
    add(12, vary(-4_999), 'AMAZON EU S.A R.L.', 'Amazon.de Bestellung 302-1234567', { bookingText: 'LASTSCHRIFT' });
    // Für die Hinweise: eine doppelte Abbuchung und ein ungewöhnlich großer Einkauf
    if (m === 0) add(Math.min(13, maxDay), -4_999, 'AMAZON EU S.A R.L.', 'Amazon.de Bestellung 302-1234567', { bookingText: 'LASTSCHRIFT' });
    if (m === 0) add(Math.min(17, maxDay), -21_490, 'REWE Markt GmbH', 'REWE SAGT DANKE 4712', { bookingText: 'KARTENZAHLUNG' });
    add(14, -2_990, 'FitX Deutschland GmbH', 'Mitgliedsbeitrag', { bookingText: 'LASTSCHRIFT' });
    add(15, -50_000, 'Max Mustermann', 'Sparrate', { counterpartyIban: tagesgeld.iban, bookingText: 'UEBERWEISUNG' });
    add(16, vary(-3_670), 'Pizzeria Da Mario', 'Kartenzahlung', { bookingText: 'KARTENZAHLUNG' });
    add(18, -11_350, 'Allianz Versicherungs-AG', 'Haftpflicht Beitrag', { bookingText: 'LASTSCHRIFT' });
    add(20, vary(-5_623), 'Lidl sagt Danke', 'Lidl Filiale 0815', { bookingText: 'KARTENZAHLUNG' });
    add(22, -1_290, 'Spotify AB', 'Spotify Premium', { bookingText: 'LASTSCHRIFT' });
    add(24, vary(-7_900), 'Zalando SE', 'Zalando Bestellung', { bookingText: 'LASTSCHRIFT' });
    add(25, vary(-1_480), 'Kino am Markt', 'Kartenzahlung', { bookingText: 'KARTENZAHLUNG' });
    add(27, vary(-4_820), 'ALDI SUED', 'ALDI SUED Filiale', { bookingText: 'KARTENZAHLUNG' });
    add(28, vary(-2_300), 'Unbekannter Händler 42', 'Kartenzahlung 28.', { bookingText: 'KARTENZAHLUNG' });
    txs.push(tx(tagesgeld.id, day(m, 15), 50_000, 'Sparkasse Girokonto', 'Sparrate', { counterpartyIban: giro.iban }));
    if (m === -1) txs.push(tx(tagesgeld.id, day(m, 30), 1_420, 'Trade Republic', 'Zinsen', { bookingText: 'Zinsen' }));
  }
  txs.push(tx(bar.id, day(0, Math.min(3, maxDay)), -850, 'Bäckerei Schmidt', 'Brötchen', { source: 'manual', bookingText: null }));
  applyRules();
  // Umbuchungen zwischen eigenen Konten
  const own = new Set(accounts.map((a) => a.iban).filter(Boolean));
  for (const t of txs) {
    if (t.counterpartyIban && own.has(t.counterpartyIban)) {
      t.categoryId = 'b-transfer';
      t.categorySource = 'rule';
    }
  }
  imports.push({
    id: id(),
    accountId: giro.id,
    format: 'sparkasse_camt',
    fileName: 'Umsaetze_DE89370400440532013000.csv',
    imported: txs.filter((t) => t.accountId === giro.id).length,
    duplicates: 0,
    skipped: 1,
    dateFrom: day(-2, 1),
    dateTo: day(0, maxDay),
    createdAt: new Date(Date.now() - 86_400_000 * 3).toISOString(),
    undoneAt: null
  });
  for (const t of txs) if (t.accountId === giro.id) t.importId = imports[0].id;
}

if (params.get('demo')) seedDemo();

// ---------- Abfragen ----------

const alive = () => txs;

/** Für die KI-Attrappe: alle Buchungen und das Zuordnen mit Quelle „KI“. */
export const ledgerTxs = () => txs;
export function markAi(ids: string[], categoryId: string): number {
  let n = 0;
  for (const t of txs) {
    if (!ids.includes(t.id) || t.categoryId) continue;
    Object.assign(t, { categoryId, categorySource: 'ai', ruleId: null, updatedAt: stamp() });
    n++;
  }
  return n;
}

function withStats(a: (typeof accounts)[number]): Account {
  const own = alive().filter((t) => t.accountId === a.id);
  const last = own.map((t) => t.bookingDate).sort().at(-1) ?? null;
  return { ...a, balance: a.openingBalance + own.reduce((s, t) => s + t.amount, 0), transactionCount: own.length, lastBooking: last };
}

function categoryList(): Category[] {
  return categories
    .slice()
    .sort((a, b) => a.sortOrder - b.sortOrder)
    .map((c) => ({
      ...c,
      transactionCount: alive().filter((t) => t.categoryId === c.id).length,
      ruleCount: rules.filter((r) => r.categoryId === c.id).length
    }));
}

function kindOf(categoryId: string | null): CategoryKind | null {
  return categories.find((c) => c.id === categoryId)?.kind ?? null;
}

function query(f: TxFilter) {
  const children = (cid: string) => [cid, ...categories.filter((c) => c.parentId === cid).map((c) => c.id)];
  const search = f.search ? fold(f.search) : '';
  const list = alive()
    .filter((t) => !f.accountId || t.accountId === f.accountId)
    .filter((t) => !f.categoryId || (f.categoryId === 'none' ? !t.categoryId : children(f.categoryId).includes(t.categoryId ?? '')))
    .filter((t) => !f.from || t.bookingDate >= f.from)
    .filter((t) => !f.to || t.bookingDate <= f.to)
    .filter((t) => !f.direction || (f.direction === 'in' ? t.amount > 0 : t.amount < 0))
    .filter((t) => !f.importId || t.importId === f.importId)
    .filter((t) => !search || fold([t.counterparty, t.purpose, t.counterpartyIban, t.note, (Math.abs(t.amount) / 100).toFixed(2).replace('.', ',')].join(' ')).includes(search))
    .sort((a, b) => (a.bookingDate < b.bookingDate ? 1 : a.bookingDate > b.bookingDate ? -1 : 0));
  const counted = list.filter((t) => kindOf(t.categoryId) !== 'transfer');
  const offset = f.offset ?? 0;
  return {
    items: list.slice(offset, offset + (f.limit ?? 200)),
    total: list.length,
    income: counted.filter((t) => t.amount > 0).reduce((s, t) => s + t.amount, 0),
    expense: counted.filter((t) => t.amount < 0).reduce((s, t) => s + t.amount, 0)
  };
}

function monthBounds(month: string) {
  const [y, m] = month.split('-').map(Number);
  const last = new Date(y, m, 0).getDate();
  return { from: `${month}-01`, to: `${month}-${String(last).padStart(2, '0')}` };
}

function prevMonth(month: string) {
  const [y, m] = month.split('-').map(Number);
  const d = new Date(y, m - 2, 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
}

function overview(month: string) {
  const b = monthBounds(month);
  const sums = (mm: string) => {
    const q = query({ ...monthBounds(mm), limit: 0 });
    return { income: q.income, expense: q.expense };
  };
  const top = new Map<string | null, number>();
  for (const t of alive()) {
    if (t.amount >= 0 || t.bookingDate < b.from || t.bookingDate > b.to) continue;
    const c = categories.find((x) => x.id === t.categoryId);
    if (c && c.kind !== 'expense') continue;
    const key = c ? (c.parentId ?? c.id) : null;
    top.set(key, (top.get(key) ?? 0) + t.amount);
  }
  const active = accounts.filter((a) => !a.archived).map(withStats);
  return {
    accountCount: active.length,
    totalBalance: active.reduce((s, a) => s + a.balance, 0),
    month: sums(month),
    previousMonth: sums(prevMonth(month)),
    uncategorized: alive().filter((t) => !t.categoryId).length,
    topCategories: [...top.entries()]
      .sort((a, b) => a[1] - b[1])
      .slice(0, 6)
      .map(([categoryId, amount]) => ({ categoryId, amount })),
    recent: query({ limit: 8 }).items
  };
}

// ---------- Import ----------

const EMPTY_MAPPING: Mapping = {
  delimiter: ';',
  headerRow: 0,
  date: 1,
  valueDate: 2,
  amount: 14,
  debit: null,
  credit: null,
  counterparty: 11,
  iban: 12,
  bic: 13,
  purpose: 4,
  bookingText: 3,
  currency: 15,
  creditorId: 5,
  mandateRef: 6,
  endToEndRef: 9,
  status: 16,
  externalId: null,
  account: 0,
  fee: null,
  tax: null,
  dateOrder: 'dmy',
  decimalComma: true
};

function preview(path: string, accountId: string | null): ImportPreview {
  if (path.toLowerCase().endsWith('.pdf')) fail('import_format', 'pdf_not_yet');
  const iban = path.match(/DE\d{20}/)?.[0] ?? 'DE89370400440532013000';
  const matched = accounts.find((a) => a.iban === iban) ?? null;
  const target = accountId ?? matched?.id ?? null;
  const today = new Date();
  const ds = (offset: number) => {
    const x = new Date(today.getTime() - offset * 86_400_000);
    const p = (n: number) => String(n).padStart(2, '0');
    return `${x.getFullYear()}-${p(x.getMonth() + 1)}-${p(x.getDate())}`;
  };
  const raw: [number, number, string, string, string][] = [
    [0, -2_499, 'Netto Marken-Discount', 'Netto sagt Danke', 'KARTENZAHLUNG'],
    [1, -3_450, 'Shell Station', 'Shell Tankstelle 1234', 'KARTENZAHLUNG'],
    [1, -999, 'Disney Plus', 'Disney+ Abo', 'LASTSCHRIFT'],
    [2, -4_500, 'Restaurant Olive', 'Kartenzahlung', 'KARTENZAHLUNG'],
    [3, -1_850, 'Rossmann', 'Rossmann Filiale 321', 'KARTENZAHLUNG'],
    [4, -12_000, 'Max Mustermann', 'Geburtstagsgeschenk Anteil', 'UEBERWEISUNG'],
    [5, -5_000, 'Geldautomat Sparkasse', 'Bargeldauszahlung', 'BARGELDAUSZAHLUNG'],
    [6, 2_350, 'Finanzamt Musterstadt', 'Erstattung Einkommensteuer', 'GUTSCHRIFT'],
    [7, -6_342, 'REWE Markt GmbH', 'REWE SAGT DANKE 4711', 'KARTENZAHLUNG']
  ];
  const known = new Set(txs.map((t) => `${t.bookingDate}|${t.amount}|${t.counterparty}`));
  const rows: PreviewRow[] = raw.map(([off, amount, who, purpose, text], i) => {
    const date = ds(off);
    const r = ruleFor({ amount, counterparty: who, purpose, counterpartyIban: null, bookingText: text });
    const dup = known.has(`${date}|${amount}|${who}`);
    return {
      index: i,
      line: i + 2,
      bookingDate: date,
      amount,
      currency: 'EUR',
      counterparty: who,
      purpose,
      bookingText: text,
      status: dup ? 'duplicate' : 'new',
      categoryId: r?.categoryId ?? null,
      matches: null
    };
  });
  rows.push({
    index: rows.length,
    line: rows.length + 2,
    bookingDate: ds(0),
    amount: -1_299,
    currency: 'EUR',
    counterparty: 'Amazon Marketplace',
    purpose: 'Umsatz vorgemerkt',
    bookingText: 'KARTENZAHLUNG',
    status: 'pending',
    categoryId: null,
    matches: null
  });
  const manual = txs.find((t) => t.source === 'manual');
  if (manual) {
    rows.push({
      index: rows.length,
      line: rows.length + 2,
      bookingDate: manual.bookingDate,
      amount: manual.amount,
      currency: 'EUR',
      counterparty: 'BAECKEREI SCHMIDT',
      purpose: 'Kartenzahlung',
      bookingText: 'KARTENZAHLUNG',
      status: 'possible',
      categoryId: null,
      matches: { bookingDate: manual.bookingDate, amount: manual.amount, counterparty: manual.counterparty, manual: true }
    });
  }
  const count = (s: PreviewRow['status']) => rows.filter((r) => r.status === s).length;
  const last = imports.filter((x) => x.accountId === target && !x.undoneAt).at(0) ?? null;
  const p: ImportPreview = {
    id: id(),
    fileName: path.split(/[\\/]/).pop() ?? path,
    format: 'sparkasse_camt',
    mapping: EMPTY_MAPPING,
    columns: ['Auftragskonto', 'Buchungstag', 'Valutadatum', 'Buchungstext', 'Verwendungszweck', 'Glaeubiger ID', 'Mandatsreferenz', 'Kundenreferenz (End-to-End)', 'Sammlerreferenz', 'Lastschrift Ursprungsbetrag', 'Auslagenersatz Ruecklastschrift', 'Beguenstigter/Zahlungspflichtiger', 'Kontonummer/IBAN', 'BIC (SWIFT-Code)', 'Betrag', 'Waehrung', 'Info'],
    sample: [],
    accountIban: iban,
    matchedAccountId: matched?.id ?? null,
    accountId: target,
    previousImport: last ? { createdAt: last.createdAt, imported: last.imported } : null,
    rows,
    errors: [{ line: rows.length + 2, reason: 'amount', text: `${iban};31.12.26;;;Saldo;;;;;;;;;;;EUR;` }],
    counts: { new: count('new'), duplicate: count('duplicate'), possible: count('possible'), pending: count('pending'), errors: 1, zero: 0 },
    dateFrom: rows.map((r) => r.bookingDate).sort()[0] ?? null,
    dateTo: rows.map((r) => r.bookingDate).sort().at(-1) ?? null
  };
  pending = { preview: p, rows };
  return p;
}

function commit(previewId: string, accountId: string, selected: number[]) {
  if (!pending || pending.preview.id !== previewId) fail('import_format', 'expired');
  const { preview: p, rows } = pending!;
  const importId = id();
  let imported = 0;
  let categorized = 0;
  for (const r of rows) {
    if (!selected.includes(r.index) || r.status === 'duplicate' || r.status === 'pending') continue;
    const t = tx(accountId, r.bookingDate, r.amount, r.counterparty ?? '', r.purpose ?? '', { bookingText: r.bookingText, importId });
    const rule = ruleFor(t);
    if (rule) {
      t.categoryId = rule.categoryId;
      t.categorySource = 'rule';
      t.ruleId = rule.id;
      categorized++;
    }
    txs.push(t);
    imported++;
  }
  const duplicates = rows.filter((r) => r.status === 'duplicate').length;
  const skipped = rows.length - imported - duplicates + p.counts.errors;
  imports.unshift({
    id: importId,
    accountId,
    format: p.format,
    fileName: p.fileName,
    imported,
    duplicates,
    skipped,
    dateFrom: p.dateFrom,
    dateTo: p.dateTo,
    createdAt: stamp(),
    undoneAt: null
  });
  pending = null;
  return { importId, imported, duplicates, skipped, categorized };
}

// ---------- Befehle ----------

export function ledgerMock(cmd: string, args: Record<string, any>): { handled: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'accounts_list':
      return ok(accounts.map(withStats));
    case 'account_save': {
      const i = args.input as AccountInput;
      if (!i.name?.trim()) fail('invalid', 'name');
      const iban = i.iban ? i.iban.replace(/\s/g, '').toUpperCase() : null;
      if (i.id) {
        const a = accounts.find((x) => x.id === i.id) ?? fail('not_found');
        Object.assign(a!, { name: i.name, kind: i.kind ?? a!.kind, institution: i.institution ?? null, iban, archived: !!i.archived });
        if (i.overdraftLimit != null) a!.overdraftLimit = i.overdraftLimit > 0 ? i.overdraftLimit : null;
        return ok(withStats(a!));
      }
      const a = { id: id(), name: i.name, kind: i.kind ?? 'giro', institution: i.institution ?? null, iban, currency: 'EUR', openingBalance: i.openingBalance ?? 0, overdraftLimit: i.overdraftLimit || null, color: null, archived: false, createdAt: stamp() };
      accounts.push(a);
      return ok(withStats(a));
    }
    case 'account_set_balance': {
      const a = accounts.find((x) => x.id === args.id) ?? fail('not_found');
      const current = withStats(a!).balance;
      a!.openingBalance += args.balance - current;
      return ok(withStats(a!));
    }
    case 'account_delete': {
      const n = txs.filter((t) => t.accountId === args.id).length;
      txs = txs.filter((t) => t.accountId !== args.id);
      accounts = accounts.filter((a) => a.id !== args.id);
      return ok(n);
    }
    case 'categories_list':
      return ok(categoryList());
    case 'category_save': {
      const i = args.input;
      const parent = i.parentId ? categories.find((c) => c.id === i.parentId) : null;
      if (i.id) {
        const c = categories.find((x) => x.id === i.id) ?? fail('not_found');
        Object.assign(c!, { name: i.name ?? (c!.builtinKey ? null : c!.name), parentId: i.parentId ?? null, kind: parent?.kind ?? i.kind ?? c!.kind, color: i.color ?? null });
        return ok(categoryList().find((x) => x.id === i.id));
      }
      if (!i.name?.trim()) fail('invalid', 'name');
      const c = { id: id(), parentId: i.parentId ?? null, builtinKey: null, name: i.name, kind: parent?.kind ?? i.kind ?? 'expense', color: i.color ?? null, sortOrder: (parent?.sortOrder ?? 9000) + 50 };
      categories.push(c);
      return ok(categoryList().find((x) => x.id === c.id));
    }
    case 'category_reset_name': {
      const c = categories.find((x) => x.id === args.id);
      if (c) c.name = null;
      return ok(categoryList().find((x) => x.id === args.id));
    }
    case 'category_delete': {
      const c = categories.find((x) => x.id === args.id) ?? fail('not_found');
      const ids = [c!.id, ...categories.filter((x) => x.parentId === c!.id).map((x) => x.id)];
      let moved = 0;
      for (const t of txs) if (ids.includes(t.categoryId ?? '')) {
        t.categoryId = c!.parentId;
        moved++;
      }
      const removedRules = rules.filter((r) => ids.includes(r.categoryId)).length;
      rules = rules.filter((r) => !ids.includes(r.categoryId));
      categories = categories.filter((x) => !ids.includes(x.id));
      return ok({ categories: ids.length, transactions: moved, rules: removedRules });
    }
    case 'rules_list':
      return ok(rules.slice().sort((a, b) => Number(a.builtin) - Number(b.builtin) || b.priority - a.priority));
    case 'rule_save': {
      const i = args.input as RuleInput;
      if (!i.pattern?.trim()) fail('invalid', 'pattern');
      if (!i.categoryId) fail('invalid', 'category');
      const values = { categoryId: i.categoryId, field: i.field, operator: i.operator, pattern: i.pattern.trim(), direction: i.direction ?? null, amountMin: i.amountMin ?? null, amountMax: i.amountMax ?? null, priority: i.priority ?? 0, enabled: i.enabled ?? true };
      if (i.id) {
        const r = rules.find((x) => x.id === i.id) ?? fail('not_found');
        Object.assign(r!, values);
        return ok(r);
      }
      const r: Rule = { id: id(), ...values, builtin: false, createdAt: stamp() };
      rules.push(r);
      return ok(r);
    }
    case 'rule_delete':
      rules = rules.filter((r) => r.id !== args.id);
      return ok();
    case 'rule_test': {
      const i = args.input as RuleInput;
      const probe: Rule = { id: 'probe', builtin: false, createdAt: '', direction: null, amountMin: null, amountMax: null, priority: 0, ...i, enabled: true } as Rule;
      const hits = alive().filter((t) => matches(probe, t));
      return ok({ count: hits.length, samples: hits.slice(0, 5).map((t) => ({ bookingDate: t.bookingDate, amount: t.amount, counterparty: t.counterparty, purpose: t.purpose })) });
    }
    case 'rules_apply':
      return ok(applyRules());
    case 'transactions_query':
      return ok(query(args.filter ?? {}));
    case 'transaction_save': {
      const i = args.input as TxInput;
      if (i.id) {
        const t = txs.find((x) => x.id === i.id) ?? fail('not_found');
        if (t!.source === 'manual') Object.assign(t!, { accountId: i.accountId, bookingDate: i.bookingDate, valueDate: i.bookingDate, amount: i.amount, counterparty: i.counterparty ?? null, purpose: i.purpose ?? null });
        if ((i.categoryId ?? null) !== t!.categoryId) Object.assign(t!, { categoryId: i.categoryId ?? null, categorySource: i.categoryId ? 'manual' : null, ruleId: null });
        t!.note = i.note ?? null;
        t!.updatedAt = stamp();
        return ok(t);
      }
      if (!i.amount) fail('invalid', 'amount');
      const t = tx(i.accountId, i.bookingDate, i.amount, i.counterparty ?? '', i.purpose ?? '', { source: 'manual', bookingText: null, note: i.note ?? null, counterpartyIban: i.counterpartyIban ?? null });
      if (i.categoryId) Object.assign(t, { categoryId: i.categoryId, categorySource: 'manual' });
      else {
        const r = ruleFor(t);
        if (r) Object.assign(t, { categoryId: r.categoryId, categorySource: 'rule', ruleId: r.id });
      }
      txs.push(t);
      return ok(t);
    }
    case 'transactions_set_category': {
      let n = 0;
      for (const t of txs) if (args.ids.includes(t.id)) {
        Object.assign(t, { categoryId: args.categoryId ?? null, categorySource: args.categoryId ? 'manual' : null, ruleId: null });
        n++;
      }
      return ok(n);
    }
    case 'transaction_delete':
      txs = txs.filter((t) => t.id !== args.id);
      return ok();
    case 'overview':
      return ok(overview(args.month));
    case 'import_preview':
      return ok(preview(args.request.path, args.request.accountId ?? null));
    case 'import_commit':
      return ok(commit(args.previewId, args.accountId, args.selected));
    case 'imports_history':
      return ok(imports);
    case 'import_undo': {
      const rec = imports.find((x) => x.id === args.id) ?? fail('not_found');
      const n = txs.filter((t) => t.importId === args.id).length;
      txs = txs.filter((t) => t.importId !== args.id);
      rec!.undoneAt = stamp();
      return ok(n);
    }
    default:
      return { handled: false };
  }
}
