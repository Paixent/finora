// Nur für die Entwicklung im Browser: ahmt den Rust-Kern nach.
// URL-Parameter: ?state=needs_setup|locked|unlocked&platform=windows|macos&auth=off&update=available&demo=1
import { aiMock } from './mock-ai';
import { commitmentsMock } from './mock-commitments';
import { extensionsMock } from './mock-extensions';
import { ledgerMock } from './mock-ledger';
import { planningMock } from './mock-planning';
import { reportsMock } from './mock-reports';
import { wealthMock } from './mock-wealth';
import type { Config, LogEntry, LogFilter, Status, UpdateStatus } from './types';
import { version as appVersion } from '../../package.json';

const params = new URLSearchParams(location.search);
const platform = params.get('platform') ?? 'windows';
const authOff = params.get('auth') === 'off';

let state = (params.get('state') as Status['state']) ?? 'needs_setup';
let config: Config = {
  language: params.get('lang'),
  appearance: (params.get('mode') as Config['appearance']) ?? 'system',
  theme: params.get('theme') ?? 'finora-rot',
  themes: (params.get('themes') ?? params.get('theme') ?? 'finora-rot').split(','),
  marketplaceSources: [],
  autoUpdate: true,
  autoLockMinutes: 10,
  authMode: 'system',
  lastVersion: '0.1.0'
};
const now = Date.now();
const iso = (minutesAgo: number) => new Date(now - minutesAgo * 60_000).toISOString();
let log: LogEntry[] = [
  { id: 1, ts: iso(4000), level: 'info', category: 'app', action: 'app.started', details: { version: '0.1.0' } },
  { id: 2, ts: iso(3999), level: 'info', category: 'security', action: 'security.vault_created', details: { authMode: 'system' } },
  { id: 3, ts: iso(3998), level: 'info', category: 'security', action: 'security.recovery_key_saved', details: {} },
  { id: 4, ts: iso(1440), level: 'info', category: 'app', action: 'app.started', details: { version: '0.1.0' } },
  { id: 5, ts: iso(1439), level: 'warn', category: 'security', action: 'security.unlock_failed', details: { reason: 'auth_canceled' } },
  { id: 6, ts: iso(1438), level: 'info', category: 'security', action: 'security.unlocked', details: { method: 'windows_hello' } },
  { id: 7, ts: iso(1430), level: 'info', category: 'settings', action: 'settings.changed', details: { fields: ['appearance', 'autoLockMinutes'] } },
  { id: 8, ts: iso(1300), level: 'info', category: 'security', action: 'security.locked', details: { reason: 'auto' } },
  { id: 9, ts: iso(30), level: 'info', category: 'update', action: 'update.installed', details: { from: '0.1.0', to: '0.1.1' } },
  { id: 10, ts: iso(29), level: 'info', category: 'app', action: 'app.started', details: { version: '0.1.1' } },
  { id: 11, ts: iso(28), level: 'info', category: 'update', action: 'update.checked', details: { current: '0.1.1', result: 'up_to_date' } },
  { id: 12, ts: iso(27), level: 'info', category: 'security', action: 'security.unlocked', details: { method: 'windows_hello' } },
  { id: 13, ts: iso(20), level: 'info', category: 'ai', action: 'ai.settings_changed', details: { fields: ['enabled', 'provider'], enabled: true, provider: 'claude' } },
  { id: 14, ts: iso(19), level: 'info', category: 'ai', action: 'ai.key_saved', details: { provider: 'claude' } },
  { id: 15, ts: iso(18), level: 'warn', category: 'ai', action: 'ai.tested', details: { provider: 'claude', model: 'claude-opus-5-5', ok: false, reason: 'auth' } },
  { id: 16, ts: iso(12), level: 'info', category: 'ai', action: 'ai.request', details: { provider: 'claude', model: 'claude-opus-5-5', items: 9, transactions: 14, requests: 1, failed: 0 } },
  { id: 17, ts: iso(11), level: 'info', category: 'ai', action: 'ai.applied', details: { transactions: 12, rules: 3, byRules: 0 } },
  { id: 18, ts: iso(9), level: 'info', category: 'plugins', action: 'plugin.enabled', details: { id: 'verleihen', version: '1.0.0', permissions: ['storage'] } },
  { id: 19, ts: iso(8), level: 'info', category: 'plugins', action: 'plugin.enabled', details: { id: 'monatsabschluss', version: '1.0.0', permissions: ['storage', 'reports', 'budgets'] } },
  { id: 20, ts: iso(7), level: 'info', category: 'extensions', action: 'marketplace.loaded', details: { sources: 2, items: 4, failed: ['beispiel/finora-themes'] } },
  { id: 21, ts: iso(6), level: 'info', category: 'extensions', action: 'marketplace.installed', details: { kind: 'theme', id: 'mitternacht', version: '1.0.0', previous: null, source: 'Paixent/finora' } },
  { id: 22, ts: iso(5), level: 'info', category: 'settings', action: 'settings.changed', details: { fields: ['themes'] } },
  { id: 23, ts: iso(4), level: 'warn', category: 'extensions', action: 'locale.generated', details: { code: 'fr', name: 'Français', provider: 'claude', model: 'claude-opus-5-5', reason: 'quota' } },
  { id: 24, ts: iso(3), level: 'info', category: 'plugins', action: 'plugin.removed', details: { id: 'zinsrechner', name: { de: 'Zinsrechner', en: 'Interest calculator' }, dataDeleted: true } }
];
let nextId = 25;
const updateListeners = new Set<(s: UpdateStatus) => void>();

function add(level: LogEntry['level'], category: string, action: string, details: Record<string, unknown> = {}) {
  log.push({ id: nextId++, ts: new Date().toISOString(), level, category, action, details });
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

function filtered(f: LogFilter) {
  return log
    .filter((e) => !f.category || e.category === f.category)
    .filter((e) => !f.level || e.level === f.level)
    .filter((e) => !f.search || (e.action + JSON.stringify(e.details)).toLowerCase().includes(f.search.toLowerCase()))
    .filter((e) => !f.from || e.ts >= f.from)
    .filter((e) => !f.to || e.ts <= (f.to.length === 10 ? `${f.to}T23:59:59.999Z` : f.to))
    .sort((a, b) => (a.ts < b.ts ? 1 : -1));
}

export async function mockInvoke(cmd: string, args: Record<string, any> = {}): Promise<unknown> {
  await wait(120);
  switch (cmd) {
    case 'app_status':
      return {
        state,
        auth: {
          method: platform === 'macos' ? 'touch_id' : 'windows_hello',
          available: !authOff,
          detail: authOff ? 'Windows Hello ist für dieses Benutzerkonto nicht eingerichtet' : null
        },
        config,
        version: appVersion,
        platform,
        keystore: platform === 'macos' ? 'macos_keychain' : 'windows_credential_manager',
        dataDir: platform === 'macos'
          ? '/Users/denis/Library/Application Support/io.github.paixent.finora'
          : 'C:\\Users\\Denis\\AppData\\Local\\io.github.paixent.finora'
      } satisfies Status;
    case 'setup_vault':
      await wait(900);
      state = 'unlocked';
      config.authMode = args.useSystemAuth ? 'system' : 'none';
      add('info', 'security', 'security.vault_created', { authMode: config.authMode });
      return { recoveryKey: 'K7QMZ-3HXWA-PL2VN-Q8RTE-YB4DS-JF6CU-MN5GH-WZ3KA-XR7TL-EQ2VB-HD4' };
    case 'unlock':
      await wait(700);
      state = 'unlocked';
      add('info', 'security', 'security.unlocked', { method: platform === 'macos' ? 'touch_id' : 'windows_hello' });
      return;
    case 'unlock_with_recovery':
      await wait(300);
      if (String(args.code).replace(/[-\s]/g, '').length < 50) throw { code: 'recovery_format', message: '' };
      state = 'unlocked';
      return;
    case 'lock':
      add('info', 'security', 'security.locked', { reason: args.reason ?? 'manual' });
      state = 'locked';
      return;
    case 'reset_vault':
      state = 'needs_setup';
      return 'finora-backup-20261219-091500.db';
    case 'get_config':
      return config;
    case 'set_config':
      config = { ...args.config, authMode: config.authMode, lastVersion: config.lastVersion };
      config.themes = config.themes?.length ? [...new Set(config.themes)] : ['finora-rot'];
      config.theme = config.themes[0];
      return config;
    case 'security_info':
      return {
        cipher: '4.21.0 community',
        schemaVersion: 1,
        createdAt: iso(4000),
        createdWithVersion: '0.1.0',
        keystore: platform === 'macos' ? 'macos_keychain' : 'windows_credential_manager',
        authMode: config.authMode
      };
    case 'logbook_query': {
      const f = args.filter as LogFilter;
      const all = filtered(f);
      const offset = f.offset ?? 0;
      return { entries: all.slice(offset, offset + (f.limit ?? 200)), total: all.length };
    }
    case 'logbook_categories':
      return [...new Set(log.map((e) => e.category))].sort();
    case 'logbook_export':
      return filtered(args.filter).length;
    case 'save_recovery_file':
    case 'log_event':
      return;
    case 'check_for_updates':
      simulateUpdate(args.install ?? config.autoUpdate);
      return;
    default: {
      const result = ledgerMock(cmd, args);
      if (result.handled) return result.value;
      const commitments = commitmentsMock(cmd, args);
      if (commitments.handled) return commitments.value;
      const planning = planningMock(cmd, args);
      if (planning.handled) return planning.value;
      const wealth = wealthMock(cmd, args);
      if (wealth.handled) return wealth.value;
      const reports = reportsMock(cmd, args);
      if (reports.handled) return reports.value;
      const ai = await aiMock(cmd, args);
      if (ai.handled) return ai.value;
      const ext = await extensionsMock(cmd, args, config);
      if (ext.handled) return ext.value;
      throw { code: 'other', message: `Unbekannter Befehl ${cmd}` };
    }
  }
}

async function simulateUpdate(install: boolean) {
  const emit = (s: UpdateStatus) => updateListeners.forEach((cb) => cb(s));
  emit({ stage: 'checking' });
  await wait(600);
  if (params.get('update') !== 'available') {
    emit({ stage: 'upToDate', current: '0.1.1' });
    return;
  }
  emit({ stage: 'available', version: '9.9.9', current: appVersion, notes: null });
  if (!install) return;
  const total = 9_400_000;
  for (let d = 0; d <= total; d += 1_200_000) {
    emit({ stage: 'downloading', version: '0.2.0', downloaded: d, total });
    await wait(params.get('hold') ? 100000 : 400);
  }
  emit({ stage: 'installing', version: '0.2.0' });
}

export function mockOnUpdate(cb: (s: UpdateStatus) => void) {
  updateListeners.add(cb);
  return () => updateListeners.delete(cb);
}
