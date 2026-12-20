// Typen, die den Strukturen im Rust-Kern entsprechen (src-tauri/src).

export type VaultState = 'needs_setup' | 'locked' | 'unlocked';
export type AuthMethod = 'windows_hello' | 'touch_id' | 'macos_password' | 'none';
export type AuthMode = 'system' | 'none';
export type Appearance = 'system' | 'light' | 'dark';

export interface AuthInfo {
  method: AuthMethod;
  available: boolean;
  detail: string | null;
}

export interface Config {
  language: string | null;
  appearance: Appearance;
  /** Oberstes aktives Theme (Kurzform von `themes[0]`) */
  theme: string;
  /** Aktive Themes, oberstes zuerst (wie Texture Packs) */
  themes: string[];
  /** Eigene Marketplace-Quellen (`owner/repo` auf GitHub) */
  marketplaceSources: string[];
  autoUpdate: boolean;
  autoLockMinutes: number;
  authMode: AuthMode;
  lastVersion: string | null;
}

export interface Status {
  state: VaultState;
  auth: AuthInfo;
  config: Config;
  version: string;
  platform: 'windows' | 'macos' | 'linux' | string;
  keystore: string;
  dataDir: string;
}

export interface SecurityInfo {
  cipher: string;
  schemaVersion: number;
  createdAt: string | null;
  createdWithVersion: string | null;
  keystore: string;
  authMode: AuthMode;
}

export type Level = 'info' | 'warn' | 'error';

export interface LogEntry {
  id?: number;
  ts: string;
  level: Level;
  category: string;
  action: string;
  details: Record<string, unknown>;
}

export interface LogFilter {
  category?: string | null;
  level?: Level | null;
  search?: string | null;
  from?: string | null;
  to?: string | null;
  limit?: number;
  offset?: number;
}

export interface LogPage {
  entries: LogEntry[];
  total: number;
}

export type UpdateStatus =
  | { stage: 'checking' }
  | { stage: 'upToDate'; current: string }
  | { stage: 'available'; version: string; current: string; notes: string | null }
  | { stage: 'downloading'; version: string; downloaded: number; total: number | null }
  | { stage: 'installing'; version: string }
  | { stage: 'restarting'; version: string }
  | { stage: 'disabled' }
  | { stage: 'error'; message: string; phase: 'check' | 'install' };


export interface ApiError {
  code: string;
  message: string;
  /** Bei `invalid`: Feld, bei `import_format`: Grund */
  detail?: string | null;
}

// ---------- Konten, Buchungen, Kategorien, Regeln ----------

export type AccountKind = 'giro' | 'savings' | 'credit_card' | 'cash' | 'paypal' | 'depot' | 'other';

export interface Account {
  id: string;
  name: string;
  kind: AccountKind;
  institution: string | null;
  iban: string | null;
  currency: string;
  openingBalance: number;
  color: string | null;
  archived: boolean;
  /** Dispo-Rahmen in Cent (positiv), falls eingetragen */
  overdraftLimit: number | null;
  /** Cent */
  balance: number;
  transactionCount: number;
  lastBooking: string | null;
  createdAt: string;
}

export interface AccountInput {
  id?: string | null;
  name: string;
  kind?: AccountKind;
  institution?: string | null;
  iban?: string | null;
  currency?: string | null;
  color?: string | null;
  archived?: boolean;
  openingBalance?: number | null;
  /** Dispo-Rahmen in Cent; 0 = keiner, weglassen = unverändert */
  overdraftLimit?: number | null;
}

export type CategoryKind = 'expense' | 'income' | 'transfer';

export interface Category {
  id: string;
  parentId: string | null;
  builtinKey: string | null;
  name: string | null;
  kind: CategoryKind;
  color: string | null;
  sortOrder: number;
  transactionCount: number;
  ruleCount: number;
}

export interface CategoryInput {
  id?: string | null;
  parentId?: string | null;
  name?: string | null;
  kind?: CategoryKind;
  color?: string | null;
}

export type RuleField = 'any' | 'counterparty' | 'purpose' | 'iban';
export type RuleOp = 'contains' | 'equals' | 'starts_with';
export type Direction = 'in' | 'out';

export interface Rule {
  id: string;
  categoryId: string;
  field: RuleField;
  operator: RuleOp;
  pattern: string;
  direction: Direction | null;
  amountMin: number | null;
  amountMax: number | null;
  priority: number;
  enabled: boolean;
  builtin: boolean;
  createdAt: string;
}

export interface RuleInput {
  id?: string | null;
  categoryId: string;
  field: RuleField;
  operator: RuleOp;
  pattern: string;
  direction?: Direction | null;
  amountMin?: number | null;
  amountMax?: number | null;
  priority?: number;
  enabled?: boolean;
}

export interface RuleTest {
  count: number;
  samples: { bookingDate: string; amount: number; counterparty: string | null; purpose: string | null }[];
}

export type TxSource = 'manual' | 'csv' | 'fints' | 'pdf';

export interface Transaction {
  id: string;
  accountId: string;
  bookingDate: string;
  valueDate: string | null;
  amount: number;
  currency: string;
  counterparty: string | null;
  counterpartyIban: string | null;
  counterpartyBic: string | null;
  purpose: string | null;
  bookingText: string | null;
  creditorId: string | null;
  mandateRef: string | null;
  endToEndRef: string | null;
  categoryId: string | null;
  categorySource: 'manual' | 'rule' | 'ai' | null;
  ruleId: string | null;
  note: string | null;
  source: TxSource;
  importId: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface TxFilter {
  accountId?: string | null;
  categoryId?: string | null;
  search?: string | null;
  from?: string | null;
  to?: string | null;
  direction?: Direction | null;
  importId?: string | null;
  limit?: number;
  offset?: number;
}

export interface TxPage {
  items: Transaction[];
  total: number;
  income: number;
  expense: number;
}

export interface TxInput {
  id?: string | null;
  accountId: string;
  bookingDate: string;
  amount: number;
  counterparty?: string | null;
  counterpartyIban?: string | null;
  purpose?: string | null;
  categoryId?: string | null;
  note?: string | null;
}

export interface Overview {
  accountCount: number;
  totalBalance: number;
  month: { income: number; expense: number };
  previousMonth: { income: number; expense: number };
  uncategorized: number;
  topCategories: { categoryId: string | null; amount: number }[];
  recent: Transaction[];
}

// ---------- Import ----------

export type ImportFormat = 'sparkasse_camt' | 'sparkasse_mt940' | 'trade_republic' | 'generic';
export type DateOrder = 'dmy' | 'ymd' | 'mdy';

export interface Mapping {
  delimiter: string;
  headerRow: number;
  date: number | null;
  valueDate: number | null;
  amount: number | null;
  debit: number | null;
  credit: number | null;
  counterparty: number | null;
  iban: number | null;
  bic: number | null;
  purpose: number | null;
  bookingText: number | null;
  currency: number | null;
  creditorId: number | null;
  mandateRef: number | null;
  endToEndRef: number | null;
  status: number | null;
  externalId: number | null;
  account: number | null;
  fee: number | null;
  tax: number | null;
  dateOrder: DateOrder;
  decimalComma: boolean;
}

export type RowStatus = 'new' | 'duplicate' | 'possible' | 'pending';

export interface PreviewRow {
  index: number;
  line: number;
  bookingDate: string;
  amount: number;
  currency: string;
  counterparty: string | null;
  purpose: string | null;
  bookingText: string | null;
  status: RowStatus;
  categoryId: string | null;
  matches: { bookingDate: string; amount: number; counterparty: string | null; manual: boolean } | null;
}

export interface ImportPreview {
  id: string;
  fileName: string;
  format: ImportFormat;
  mapping: Mapping;
  columns: string[];
  sample: string[][];
  accountIban: string | null;
  matchedAccountId: string | null;
  accountId: string | null;
  previousImport: { createdAt: string; imported: number } | null;
  rows: PreviewRow[];
  errors: { line: number; reason: string; text: string }[];
  counts: { new: number; duplicate: number; possible: number; pending: number; errors: number; zero: number };
  dateFrom: string | null;
  dateTo: string | null;
}

export interface ImportResult {
  importId: string;
  imported: number;
  duplicates: number;
  skipped: number;
  categorized: number;
}

export interface ImportRecord {
  id: string;
  accountId: string;
  format: ImportFormat;
  fileName: string | null;
  imported: number;
  duplicates: number;
  skipped: number;
  dateFrom: string | null;
  dateTo: string | null;
  createdAt: string;
  undoneAt: string | null;
}

// ---------- KI ----------

export type AiProvider = 'claude' | 'claude_code' | 'openai' | 'gemini' | 'mistral' | 'ollama';

export interface AiSettings {
  enabled: boolean;
  provider: AiProvider;
  /** Gewähltes Modell je Anbieter (fehlt = Standard) */
  models: Partial<Record<AiProvider, string>>;
  ollamaUrl: string;
  claudeCodePath: string;
  sendAmounts: boolean;
  hidePeople: boolean;
  privateNames: string[];
  learn: boolean;
}

export interface AiSettingsView {
  settings: AiSettings;
  /** Ende der gespeicherten Schlüssel, z. B. „…x7Qa“ */
  keys: Partial<Record<AiProvider, string>>;
  defaultModels: Record<AiProvider, string>;
}

export interface AiProbe {
  available: boolean;
  detail: string | null;
  models: string[];
}

export interface AiTestResult {
  provider: AiProvider;
  model: string;
  durationMs: number;
  correct: boolean;
}

export interface AiItem {
  item: number;
  counterparty: string | null;
  purpose: string | null;
  bookingText: string | null;
  amount: number | null;
  direction: Direction;
  count: number;
  person: boolean;
}

export interface AiPreview {
  id: string;
  provider: AiProvider;
  model: string;
  items: AiItem[];
  transactions: number;
  remaining: number;
  examples: number;
  categories: number;
  systemPrompt: string;
  payloads: string[];
}

export type AiConfidence = 'high' | 'medium' | 'low';

export interface AiSuggestion {
  item: number;
  ids: string[];
  categoryId: string | null;
  confidence: AiConfidence;
  rule: { field: RuleField; operator: RuleOp; pattern: string; direction: Direction } | null;
}

export interface AiRunResult {
  suggestions: AiSuggestion[];
  failed: number;
  requests: number;
  error: ApiError | null;
  durationMs: number;
}

export interface AiApplyResult {
  transactions: number;
  rules: number;
  byRules: number;
}

// ---------- Verträge, Abos, Ratenkäufe ----------

export type Interval = 'weekly' | 'biweekly' | 'monthly' | 'quarterly' | 'half_yearly' | 'yearly';
export type ContractKind = 'subscription' | 'contract' | 'insurance' | 'standing_order' | 'loan' | 'income' | 'other';
export type NoticeUnit = 'days' | 'weeks' | 'months';

export interface Contract {
  id: string;
  name: string;
  kind: ContractKind;
  accountId: string | null;
  categoryId: string | null;
  /** Vereinbarter Betrag je Zahlung in Cent (negativ = Ausgabe) */
  amount: number;
  interval: Interval;
  nextDate: string | null;
  matchPattern: string | null;
  termEnd: string | null;
  noticeValue: number | null;
  noticeUnit: NoticeUnit | null;
  renewalMonths: number | null;
  note: string | null;
  endedAt: string | null;
  createdAt: string;
  lastDate: string | null;
  lastAmount: number | null;
  previousAmount: number | null;
  currentAmount: number;
  monthly: number;
  payments: number;
  paidLastYear: number;
  dueDate: string | null;
  currentTermEnd: string | null;
  cancelBy: string | null;
  active: boolean;
}

export interface ContractInput {
  id?: string | null;
  name: string;
  kind?: ContractKind;
  accountId?: string | null;
  categoryId?: string | null;
  amount: number;
  interval?: Interval;
  nextDate?: string | null;
  matchPattern?: string | null;
  termEnd?: string | null;
  noticeValue?: number | null;
  noticeUnit?: NoticeUnit | null;
  renewalMonths?: number | null;
  note?: string | null;
  endedAt?: string | null;
}

export interface RecurringSuggestion {
  key: string;
  name: string;
  pattern: string;
  kind: ContractKind;
  interval: Interval;
  amount: number;
  previousAmount: number | null;
  monthly: number;
  count: number;
  firstDate: string;
  lastDate: string;
  nextDate: string;
  accountId: string;
  categoryId: string | null;
  samples: { date: string; amount: number }[];
}

export type PlanKind = 'installment' | 'bnpl' | 'loan';

export interface Plan {
  id: string;
  name: string;
  kind: PlanKind;
  provider: string | null;
  accountId: string | null;
  categoryId: string | null;
  principal: number | null;
  installment: number;
  count: number;
  finalAmount: number | null;
  firstDate: string;
  interval: Interval;
  paidOffAt: string | null;
  note: string | null;
  createdAt: string;
  total: number;
  interest: number | null;
  paidCount: number;
  paidAmount: number;
  remainingAmount: number;
  nextDate: string | null;
  nextAmount: number | null;
  endDate: string;
  done: boolean;
  monthly: number;
}

export interface PlanInput {
  id?: string | null;
  name: string;
  kind?: PlanKind;
  provider?: string | null;
  accountId?: string | null;
  categoryId?: string | null;
  principal?: number | null;
  installment: number;
  count: number;
  finalAmount?: number | null;
  firstDate: string;
  interval?: Interval;
  paidOffAt?: string | null;
  note?: string | null;
}

export interface CommitmentsSummary {
  fixedMonthly: number;
  incomeMonthly: number;
  plansMonthly: number;
  debt: number;
  contracts: number;
  openPlans: number;
  upcoming: { date: string; name: string; amount: number; source: 'contract' | 'plan'; id: string }[];
  reminders: { id: string; name: string; cancelBy: string; termEnd: string | null; daysLeft: number }[];
  priceChanges: { id: string; name: string; previous: number; current: number; date: string }[];
  suggestions: number;
}

export type BudgetStatus = 'ok' | 'warn' | 'over';

export interface Budget {
  id: string;
  categoryId: string;
  /** Budget pro Monat in Cent (positiv) */
  amount: number;
  /** Im Monat ausgegeben (positiv) */
  spent: number;
  percent: number;
  status: BudgetStatus;
  /** Durchschnitt der drei Monate davor (positiv) */
  average: number;
  /** Vergangener Anteil des Monats in Prozent */
  elapsed: number;
}

export interface BudgetInput {
  id?: string | null;
  categoryId: string;
  amount: number;
}

export interface BudgetSuggestion {
  categoryId: string;
  average: number;
  amount: number;
}

export interface Scenario {
  label: string;
  /** Cent pro Monat, negativ = Ausgabe */
  amount: number;
  /** YYYY-MM */
  start: string;
  /** null = dauerhaft, 1 = einmalig */
  months: number | null;
}

export interface ForecastBasis {
  balance: number;
  monthsUsed: number;
  avgIncome: number;
  avgExpense: number;
  fixedIncome: number;
  fixedExpense: number;
  plans: number;
  variableIncome: number;
  variableExpense: number;
}

export interface ForecastMonth {
  month: string;
  fixedIncome: number;
  fixedExpense: number;
  plans: number;
  variableIncome: number;
  variableExpense: number;
  scenarios: number;
  net: number;
  balance: number;
  baseBalance: number;
}

export interface Forecast {
  today: string;
  basis: ForecastBasis;
  months: ForecastMonth[];
}

export type AlertKind = 'overdraft' | 'budget' | 'unusual' | 'duplicate' | 'price' | 'cancel';

export interface Alert {
  key: string;
  kind: AlertKind;
  level: 'danger' | 'warn' | 'info';
  date: string;
  /** Konto-, Vertrags- oder Empfängername; bei Budgets die Kategorie-ID */
  name: string;
  amount: number;
  other: number | null;
  ids: string[];
}

// ---------- Sparziele, Vermögen, Altersvorsorge ----------

export type GoalKind = 'goal' | 'reserve' | 'emergency';
export type GoalStatus = 'done' | 'reached' | 'on_track' | 'behind' | 'open';

export interface GoalEntry {
  id: string;
  goalId: string;
  date: string;
  /** Cent, positiv = Einzahlung, negativ = Auszahlung */
  amount: number;
  note: string | null;
  createdAt: string;
}

export interface Goal {
  id: string;
  name: string;
  kind: GoalKind;
  targetAmount: number | null;
  targetDate: string | null;
  /** Geplante Sparrate pro Monat */
  monthly: number | null;
  accountId: string | null;
  note: string | null;
  doneAt: string | null;
  createdAt: string;
  saved: number;
  thisMonth: number;
  remaining: number | null;
  percent: number | null;
  monthsLeft: number | null;
  neededMonthly: number | null;
  /** YYYY-MM */
  projected: string | null;
  status: GoalStatus;
  entries: GoalEntry[];
}

export interface GoalInput {
  id?: string | null;
  name: string;
  kind: GoalKind;
  targetAmount?: number | null;
  targetDate?: string | null;
  monthly?: number | null;
  accountId?: string | null;
  note?: string | null;
  done?: boolean;
  initial?: number | null;
}

export interface EntryInput {
  id?: string | null;
  goalId: string;
  date: string;
  amount: number;
  note?: string | null;
}

export interface AccountShare {
  accountId: string;
  name: string;
  balance: number;
  allocated: number;
  free: number;
}

export interface Goals {
  goals: Goal[];
  accounts: AccountShare[];
  saved: number;
  monthly: number;
  thisMonth: number;
  emergency: { monthlyExpense: number; monthsUsed: number; suggested: number };
}

export interface NetMonth {
  /** YYYY-MM */
  month: string;
  assets: number;
  debts: number;
  net: number;
}

export interface NetWorth {
  today: string;
  assets: number;
  debts: number;
  net: number;
  accounts: { accountId: string; name: string; kind: AccountKind; balance: number }[];
  plans: { planId: string; name: string; remaining: number }[];
  history: NetMonth[];
  changeMonth: number | null;
  changeYear: number | null;
}

export interface RetirementInput {
  birthYear: number | null;
  retirementAge: number;
  untilAge: number;
  desired: number;
  pension: number;
  other: number;
  /** null = Summe der Depots */
  assets: number | null;
  saving: number;
  /** Prozent pro Jahr */
  returnRate: number;
  inflation: number;
}

export interface RetirementOutcome {
  age: number;
  years: number;
  payoutYears: number;
  realRate: number;
  gap: number;
  neededCapital: number;
  neededCapitalNominal: number;
  projectedCapital: number;
  shortfall: number;
  neededSaving: number | null;
  possiblePayout: number;
  lastsUntil: number | null;
  series: { age: number; capital: number; needed: number }[];
}

export interface Retirement {
  input: RetirementInput;
  configured: boolean;
  depots: number;
  income: number;
  assets: number;
  outcome: RetirementOutcome | null;
}

// ---------- Berichte und Export ----------

export type PeriodKind = 'month' | 'year';

export interface Period {
  kind: PeriodKind;
  /** YYYY-MM oder YYYY */
  key: string;
  from: string;
  to: string;
  complete: boolean;
}

export interface ReportTotals {
  income: number;
  /** negativ */
  expense: number;
  net: number;
  /** Prozent, eine Nachkommastelle; null ohne Einnahmen */
  rate: number | null;
  count: number;
}

export interface ReportCategoryLine {
  /** Oberkategorie, null = ohne Kategorie */
  categoryId: string | null;
  amount: number;
  previous: number;
  share: number;
  count: number;
  budget: number | null;
}

export interface ReportPayee {
  name: string;
  amount: number;
  count: number;
}

export interface ReportPoint {
  /** YYYY-MM-DD oder YYYY-MM */
  key: string;
  income: number;
  expense: number;
}

export interface Report {
  period: Period;
  previous: Period;
  totals: ReportTotals;
  previousTotals: ReportTotals;
  expenses: ReportCategoryLine[];
  income: ReportCategoryLine[];
  series: ReportPoint[];
  previousSeries: ReportPoint[];
  payees: ReportPayee[];
  largest: Transaction[];
  uncategorized: number;
  saved: number;
  netWorth: number | null;
  netWorthChange: number | null;
  firstMonth: string | null;
}

export type ExportFormat = 'pdf' | 'xlsx';

export interface ExportContext {
  lang: string;
  labels: Record<string, string>;
  number: { decimal: string; group: string; prefix: string; suffix: string; percent: string };
  datePattern: string;
  periodLabel: string;
  previousLabel: string;
  pointLabels: string[];
  categories: Record<string, { name: string; color: string | null }>;
  theme: Record<string, string>;
}

// ---------- Erweiterungen: Themes, Sprachen, Plugins, Marketplace ----------

export type LocalText = string | Record<string, string>;

export interface ThemePreview {
  theme: import('./themes.svelte').ThemeFile;
  dropped: string[];
  json: string;
  installed: string | null;
}

export interface LocaleInfo {
  code: string;
  name: string;
  version: string | null;
  author: string | null;
  translated: number;
  total: number;
  dict: Record<string, string>;
}

export interface LocaleReport {
  unknown: number;
  placeholders: string[];
  missing: number;
}

export interface LocaleSummary {
  code: string;
  name: string;
  version: string | null;
  translated: number;
  total: number;
  report: LocaleReport;
  previous: string | null;
}

export type MarketKind = 'theme' | 'language' | 'plugin';

export interface MarketItem {
  kind: MarketKind;
  id: string;
  version: string;
  name: LocalText;
  description: LocalText | null;
  author: string | null;
  repo: string | null;
  url: string;
  sha256: string;
  size: number | null;
  minAppVersion: string | null;
  colors: string[];
  permissions: string[];
  source: string;
  compatible: boolean;
  installed: string | null;
  update: boolean;
}

export interface MarketSource {
  repo: string;
  name: string | null;
  official: boolean;
  items: MarketItem[];
  error: string | null;
}

export interface MarketInstalled {
  kind: MarketKind;
  id: string;
  version: string;
  previous: string | null;
  plugin: PluginInfo | null;
}

export type PluginPermission = 'storage' | 'accounts' | 'categories' | 'transactions' | 'reports' | 'budgets';

export interface PluginView {
  id: string;
  title: LocalText;
  icon: string;
}

export interface PluginInfo {
  id: string;
  name: LocalText;
  description: LocalText | null;
  author: string | null;
  version: string;
  api: number;
  minAppVersion: string | null;
  permissions: PluginPermission[];
  pages: PluginView[];
  widgets: PluginView[];
  homepage: string | null;
  builtin: boolean;
  enabled: boolean;
  granted: PluginPermission[];
  changed: boolean;
  needsApproval: boolean;
  size: number;
  dataSize: number;
}

export interface PluginInstalled {
  plugin: PluginInfo;
  previous: string | null;
}

/** Baustein der Plugin-Oberfläche (siehe plugins/sdk/src/ui.rs). */
export type UiNode = { type: string; [key: string]: unknown };

export interface PluginReply {
  title?: string;
  ui?: UiNode[];
  state?: unknown;
  toast?: { text: string; tone?: 'ok' | 'warn' | 'danger' | 'info' };
  navigate?: string;
}

export interface PluginCall {
  id: string;
  kind: 'render' | 'action';
  target: string;
  action?: string | null;
  payload?: unknown;
  values?: Record<string, unknown>;
  state?: unknown;
  locale: string;
  categoryNames?: Record<string, string>;
}
