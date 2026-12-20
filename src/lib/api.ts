// Verbindung zum Rust-Kern. Im Browser (npm run dev ohne Tauri) springt eine
// Attrappe ein, damit sich die Oberfläche auch ohne Desktop-App ansehen lässt.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { ThemeEntry, ThemeFile } from './themes.svelte';
import type {
  Account,
  AccountInput,
  AiApplyResult,
  AiPreview,
  AiProbe,
  AiProvider,
  AiRunResult,
  AiSettings,
  AiSettingsView,
  AiTestResult,
  Alert,
  ApiError,
  Budget,
  BudgetInput,
  BudgetSuggestion,
  Category,
  CategoryInput,
  CommitmentsSummary,
  Config,
  Contract,
  ContractInput,
  EntryInput,
  ExportContext,
  ExportFormat,
  Forecast,
  Goal,
  GoalInput,
  Goals,
  ImportPreview,
  ImportRecord,
  ImportResult,
  Level,
  LogFilter,
  LocaleInfo,
  LocaleSummary,
  LogPage,
  Mapping,
  MarketInstalled,
  MarketKind,
  MarketSource,
  NetWorth,
  Overview,
  PeriodKind,
  Plan,
  PlanInput,
  PluginCall,
  PluginInfo,
  PluginInstalled,
  PluginReply,
  RecurringSuggestion,
  Report,
  Retirement,
  RetirementInput,
  Rule,
  RuleInput,
  RuleTest,
  Scenario,
  SecurityInfo,
  Status,
  ThemePreview,
  Transaction,
  TxFilter,
  TxInput,
  TxPage,
  UpdateStatus
} from './types';

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  if (import.meta.env.DEV) {
    const { mockInvoke } = await import('./mock');
    return mockInvoke(cmd, args) as Promise<T>;
  }
  throw { code: 'other', message: 'Finora läuft nicht als Desktop-App' } satisfies ApiError;
}

export function asApiError(e: unknown): ApiError {
  if (e && typeof e === 'object' && 'code' in e) return e as ApiError;
  return { code: 'other', message: String(e) };
}

export const api = {
  status: () => call<Status>('app_status'),
  setupVault: (reason: string, useSystemAuth: boolean) =>
    call<{ recoveryKey: string }>('setup_vault', { reason, useSystemAuth }),
  unlock: (reason: string) => call<void>('unlock', { reason }),
  unlockWithRecovery: (code: string) => call<void>('unlock_with_recovery', { code }),
  lock: (reason: 'manual' | 'auto' = 'manual') => call<void>('lock', { reason }),
  resetVault: () => call<string>('reset_vault'),
  getConfig: () => call<Config>('get_config'),
  setConfig: (config: Config) => call<Config>('set_config', { config }),
  securityInfo: () => call<SecurityInfo>('security_info'),
  logbookQuery: (filter: LogFilter) => call<LogPage>('logbook_query', { filter }),
  logbookCategories: () => call<string[]>('logbook_categories'),
  logbookExport: (path: string, format: 'csv' | 'json', filter: LogFilter) =>
    call<number>('logbook_export', { path, format, filter }),
  saveRecoveryFile: (path: string, contents: string) =>
    call<void>('save_recovery_file', { file: { path, contents } }),
  logEvent: (level: Level, category: string, action: string, details?: Record<string, unknown>) =>
    call<void>('log_event', { level, category, action, details }),
  checkForUpdates: (install?: boolean) => call<void>('check_for_updates', { install }),

  accounts: () => call<Account[]>('accounts_list'),
  saveAccount: (input: AccountInput) => call<Account>('account_save', { input }),
  setAccountBalance: (id: string, balance: number) => call<Account>('account_set_balance', { id, balance }),
  deleteAccount: (id: string) => call<number>('account_delete', { id }),

  categories: () => call<Category[]>('categories_list'),
  saveCategory: (input: CategoryInput) => call<Category>('category_save', { input }),
  resetCategoryName: (id: string) => call<Category>('category_reset_name', { id }),
  deleteCategory: (id: string) =>
    call<{ categories: number; transactions: number; rules: number }>('category_delete', { id }),

  rules: () => call<Rule[]>('rules_list'),
  saveRule: (input: RuleInput) => call<Rule>('rule_save', { input }),
  deleteRule: (id: string) => call<void>('rule_delete', { id }),
  testRule: (input: RuleInput) => call<RuleTest>('rule_test', { input }),
  applyRules: () => call<number>('rules_apply'),

  transactions: (filter: TxFilter) => call<TxPage>('transactions_query', { filter }),
  saveTransaction: (input: TxInput) => call<Transaction>('transaction_save', { input }),
  setCategory: (ids: string[], categoryId: string | null) =>
    call<number>('transactions_set_category', { ids, categoryId }),
  deleteTransaction: (id: string) => call<void>('transaction_delete', { id }),
  overview: (month: string) => call<Overview>('overview', { month }),

  importPreview: (path: string, accountId?: string | null, mapping?: Mapping | null) =>
    call<ImportPreview>('import_preview', { request: { path, accountId, mapping } }),
  importCommit: (previewId: string, accountId: string, selected: number[]) =>
    call<ImportResult>('import_commit', { previewId, accountId, selected }),
  importHistory: () => call<ImportRecord[]>('imports_history'),
  importUndo: (id: string) => call<number>('import_undo', { id }),

  aiSettings: () => call<AiSettingsView>('ai_settings'),
  saveAiSettings: (settings: AiSettings) => call<AiSettingsView>('ai_settings_save', { settings }),
  saveAiKey: (provider: AiProvider, key: string | null) => call<AiSettingsView>('ai_key_save', { provider, key }),
  aiProbe: (provider: AiProvider) => call<AiProbe>('ai_probe', { provider }),
  aiTest: () => call<AiTestResult>('ai_test'),
  aiPrepare: (labels: Record<string, string>, ids: string[] = []) =>
    call<AiPreview>('ai_prepare', { input: { labels, ids } }),
  aiRun: (id: string) => call<AiRunResult>('ai_run', { id }),
  aiApply: (items: { ids: string[]; categoryId: string }[], rules: RuleInput[]) =>
    call<AiApplyResult>('ai_apply', { input: { items, rules } }),

  contracts: () => call<Contract[]>('contracts_list'),
  /** `dismiss`: Schlüssel eines übernommenen Vorschlags, der dann verschwindet */
  saveContract: (input: ContractInput, dismiss: string | null = null) =>
    call<Contract>('contract_save', { input, dismiss }),
  deleteContract: (id: string) => call<void>('contract_delete', { id }),
  recurringSuggestions: () => call<RecurringSuggestion[]>('recurring_suggestions'),
  dismissSuggestion: (key: string, name: string) => call<void>('recurring_dismiss', { key, name }),
  resetSuggestions: () => call<number>('recurring_reset'),
  plans: () => call<Plan[]>('plans_list'),
  savePlan: (input: PlanInput) => call<Plan>('plan_save', { input }),
  deletePlan: (id: string) => call<void>('plan_delete', { id }),
  commitments: () => call<CommitmentsSummary>('commitments_summary'),
  budgets: (month: string) => call<Budget[]>('budgets_list', { month }),
  budgetSuggestions: () => call<BudgetSuggestion[]>('budget_suggestions'),
  saveBudget: (input: BudgetInput) => call<Budget>('budget_save', { input }),
  deleteBudget: (id: string) => call<void>('budget_delete', { id }),
  forecast: (months: number, scenarios: Scenario[] = []) => call<Forecast>('forecast', { months, scenarios }),
  alerts: () => call<Alert[]>('alerts_list'),
  dismissAlert: (key: string) => call<void>('alert_dismiss', { key }),
  resetAlerts: () => call<number>('alerts_reset'),
  goals: () => call<Goals>('goals_list'),
  saveGoal: (input: GoalInput) => call<Goal>('goal_save', { input }),
  deleteGoal: (id: string) => call<void>('goal_delete', { id }),
  saveGoalEntry: (input: EntryInput) => call<Goal>('goal_entry_save', { input }),
  deleteGoalEntry: (id: string) => call<Goal>('goal_entry_delete', { id }),
  netWorth: () => call<NetWorth>('net_worth'),
  retirement: () => call<Retirement>('retirement_get'),
  saveRetirement: (input: RetirementInput) => call<Retirement>('retirement_save', { input }),

  // Berichte und Export
  report: (kind: PeriodKind, key: string) => call<Report>('report_get', { kind, key }),
  exportReport: (kind: PeriodKind, key: string, format: ExportFormat, path: string, context: ExportContext) =>
    call<string>('report_export', { kind, key, format, path, context }),
  exportOpen: (path: string) => call<void>('export_open', { path }),
  exportReveal: (path: string) => call<void>('export_reveal', { path }),

  // Themes
  themes: () => call<ThemeEntry[]>('themes_list'),
  themeCheck: (text: string) => call<ThemePreview>('theme_check', { text }),
  themeCheckFile: (path: string) => call<ThemePreview>('theme_check_file', { path }),
  themeInstall: (text: string, source: 'file' | 'text' | 'ai') =>
    call<ThemeFile>('theme_install', { text, source }),
  themeRemove: (id: string) => call<Config>('theme_remove', { id }),
  themeExport: (id: string, path: string) => call<void>('theme_export', { id, path }),
  themePrompt: (description: string, base: string | null, language: string) =>
    call<string>('theme_prompt', { description, base, language }),
  themeGenerate: (description: string, base: string | null, language: string) =>
    call<ThemePreview>('theme_generate', { description, base, language }),

  // Sprachen
  locales: () => call<LocaleInfo[]>('locales_list'),
  localeCheckFile: (path: string) => call<LocaleSummary>('locale_check_file', { path }),
  localeInstallFile: (path: string) => call<LocaleInfo>('locale_install_file', { path }),
  localeCheck: (text: string, code: string) => call<LocaleSummary>('locale_check', { text, code }),
  localeInstall: (text: string, code: string) => call<LocaleInfo>('locale_install', { text, code }),
  localeRemove: (code: string) => call<Config>('locale_remove', { code }),
  localeExport: (code: string, path: string) => call<void>('locale_export', { code, path }),
  localePrompt: (code: string, name: string) => call<string>('locale_prompt', { code, name }),
  localeGenerate: (code: string, name: string) =>
    call<LocaleSummary>('locale_generate', { input: { code, name } }),

  // Marketplace
  marketplace: () => call<MarketSource[]>('marketplace_load'),
  marketplaceInstall: (source: string, kind: MarketKind, id: string) =>
    call<MarketInstalled>('marketplace_install', { source, kind, id }),

  // Plugins
  plugins: () => call<PluginInfo[]>('plugins_list'),
  pluginEnable: (id: string, permissions: string[]) => call<PluginInfo>('plugin_enable', { id, permissions }),
  pluginDisable: (id: string) => call<PluginInfo>('plugin_disable', { id }),
  pluginInstallFile: (path: string) => call<PluginInstalled>('plugin_install_file', { path }),
  pluginRemove: (id: string, deleteData: boolean) => call<void>('plugin_remove', { id, deleteData }),
  pluginClearData: (id: string) => call<PluginInfo>('plugin_clear_data', { id }),
  pluginExportData: (id: string, path: string) => call<number>('plugin_export_data', { id, path }),
  pluginCall: (input: PluginCall) => call<PluginReply>('plugin_call', { input })
};

/** Fortschritt beim Übersetzen einer Sprache per KI. */
export async function onLocaleProgress(cb: (p: { done: number; total: number }) => void): Promise<UnlistenFn> {
  if (!inTauri) return () => {};
  return listen<{ done: number; total: number }>('locale-progress', (e) => cb(e.payload));
}

/** Öffnen-Dialog für Erweiterungen (Theme, Sprache, Plugin). */
export async function chooseFile(filterName: string, extensions: string[]): Promise<string | null> {
  if (!inTauri) return import.meta.env.DEV ? `/tmp/beispiel.${extensions[0]}` : null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({ multiple: false, directory: false, filters: [{ name: filterName, extensions }] });
  return typeof picked === 'string' ? picked : null;
}

/** Text in die Zwischenablage (Kopier-Prompts). */
export async function copyText(text: string): Promise<void> {
  await navigator.clipboard.writeText(text);
}

/** Fortschritt einer KI-Anfrage in mehreren Teilen. */
export async function onAiProgress(cb: (p: { done: number; total: number }) => void): Promise<UnlistenFn> {
  if (!inTauri) return () => {};
  return listen<{ done: number; total: number }>('ai-progress', (e) => cb(e.payload));
}

export async function onUpdateStatus(cb: (s: UpdateStatus) => void): Promise<UnlistenFn> {
  if (inTauri) return listen<UpdateStatus>('finora://update', (e) => cb(e.payload));
  if (import.meta.env.DEV) {
    const { mockOnUpdate } = await import('./mock');
    return mockOnUpdate(cb);
  }
  return () => {};
}

/** Öffnen-Dialog für Kontoauszüge; im Browser gibt es eine Beispieldatei. */
export async function chooseImportFile(filterName: string): Promise<string | null> {
  if (!inTauri) return import.meta.env.DEV ? '/tmp/Umsaetze_DE89370400440532013000.csv' : null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: filterName, extensions: ['csv', 'CSV', 'txt'] }]
  });
  return typeof picked === 'string' ? picked : null;
}

/** Dateien, die auf das Fenster gezogen werden (nur Desktop-App). */
export async function onFileDrop(cb: (paths: string[]) => void, hover?: (over: boolean) => void): Promise<UnlistenFn> {
  if (!inTauri) return () => {};
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  return getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === 'over' || p.type === 'enter') hover?.(true);
    else if (p.type === 'leave') hover?.(false);
    else if (p.type === 'drop') {
      hover?.(false);
      cb(p.paths);
    }
  });
}

/** Speichern-Dialog; im Browser gibt es nur einen Platzhalterpfad. */
export async function chooseSavePath(defaultPath: string, filterName: string, extensions: string[]) {
  if (!inTauri) return import.meta.env.DEV ? `/tmp/${defaultPath}` : null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  return save({ defaultPath, filters: [{ name: filterName, extensions }] });
}
