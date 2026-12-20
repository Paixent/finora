// Browser-Attrappe für Themes, Sprachen, Plugins und Marketplace (nur für die Vorschau
// ohne Tauri). Die mitgelieferten Plugins laufen hier wirklich: die gebauten
// WebAssembly-Dateien aus src-tauri/bundled-plugins/ (npm run plugins:build) werden im
// Browser ausgeführt, Finoras Funktionen beantwortet diese Datei.
import { ledgerMock } from './mock-ledger';
import { version as appVersion } from '../../package.json';
import { planningMock } from './mock-planning';
import { reportsMock } from './mock-reports';
import { builtinThemes, type ThemeEntry, type ThemeFile } from './themes.svelte';
import mitternacht from '../../marketplace/themes/mitternacht.json';
import marketIndex from '../../marketplace/index.json';
import type {
  Config,
  LocaleInfo,
  LocaleSummary,
  MarketSource,
  PluginInfo,
  PluginPermission,
  ThemePreview
} from './types';
import en from './i18n/locales/en.json';

type Result = { handled: boolean; value?: unknown };
const params = new URLSearchParams(location.search);
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const fail = (detail: string, message = ''): never => {
  throw { code: 'extension', detail, message };
};

// ---------- Themes ----------

let installedThemes: ThemeEntry[] = params.get('demo') ? [{ ...(mitternacht as ThemeFile), builtin: false }] : [];
const allThemes = () => [...builtinThemes, ...installedThemes];

function checkTheme(text: string): ThemePreview {
  let theme: ThemeFile;
  try {
    const start = text.indexOf('{');
    theme = JSON.parse(text.slice(start, text.lastIndexOf('}') + 1));
  } catch (e) {
    return fail('json', String(e));
  }
  if (theme.type !== 'finora-theme' || theme.format !== 1) fail('theme_format');
  if (!/^[a-z0-9][a-z0-9-]{0,38}[a-z0-9]$/.test(theme.id ?? '')) fail('id', theme.id);
  if (builtinThemes.some((b) => b.id === theme.id)) fail('builtin', theme.id);
  theme.version ??= '1.0.0';
  return {
    theme,
    dropped: [],
    json: JSON.stringify(theme, null, 2),
    installed: installedThemes.find((x) => x.id === theme.id)?.version ?? null
  };
}

const generated: ThemeFile = {
  type: 'finora-theme',
  format: 1,
  id: 'meeresgruen',
  name: { de: 'Meeresgrün' },
  description: { de: 'Ruhiges Petrol mit warmem Sandton für die zweite Diagrammreihe.' },
  author: 'KI',
  version: '1.0.0',
  light: {
    accent: '#0f766e',
    'accent-strong': '#0b5c56',
    'accent-ink': '#ffffff',
    'accent-soft': '#e3f4f1',
    panel: '#0f766e',
    'panel-deep': '#0a4f4a',
    'panel-ink': '#ffffff',
    'chart-1': '#0f766e',
    'chart-2': '#c2410c'
  },
  dark: {
    accent: '#2dd4bf',
    'accent-strong': '#5eead4',
    'accent-ink': '#042f2b',
    'accent-soft': '#103a36',
    panel: '#0f766e',
    'panel-deep': '#0a4f4a',
    'panel-ink': '#ffffff',
    'chart-1': '#2dd4bf',
    'chart-2': '#fb923c'
  }
};

// ---------- Sprachen ----------

const TOTAL = Object.keys(en).length;
let installedLocales: LocaleInfo[] = [];

function demoLocale(code: string, name: string): LocaleInfo {
  // Für die Vorschau: ein paar Texte der Navigation, der Rest bleibt englisch.
  const fr: Record<string, string> = {
    'meta.language': name,
    'nav.overview': 'Aperçu',
    'nav.transactions': 'Opérations',
    'nav.accounts': 'Comptes',
    'nav.categories': 'Catégories',
    'nav.contracts': 'Contrats',
    'nav.budgets': 'Budgets',
    'nav.forecast': 'Prévisions',
    'nav.goals': 'Objectifs',
    'nav.wealth': 'Patrimoine',
    'nav.reports': 'Rapports',
    'nav.import': 'Importer',
    'nav.logbook': 'Journal',
    'nav.settings': 'Paramètres',
    'nav.extensions': 'Extensions',
    'nav.lock': 'Verrouiller'
  };
  return { code, name, version: '1.0.0', author: 'KI', translated: Math.round(TOTAL * 0.97), total: TOTAL, dict: fr };
}

function summary(l: LocaleInfo, previous: string | null = null): LocaleSummary {
  return {
    code: l.code,
    name: l.name,
    version: l.version,
    translated: l.translated,
    total: l.total,
    report: { unknown: 0, placeholders: [], missing: l.total - l.translated },
    previous
  };
}

// ---------- Plugins ----------

type Loaded = { module: WebAssembly.Module; manifest: Record<string, any>; size: number };
const wasmUrls = import.meta.glob('../../src-tauri/bundled-plugins/*.wasm', { query: '?url', import: 'default' });
const loaded = new Map<string, Promise<Loaded | null>>();

const BUILTIN = ['verleihen', 'monatsabschluss'];
const pluginState: Record<string, { enabled: boolean; granted: PluginPermission[] }> = {};
const storage: Record<string, Map<string, unknown>> = {};

function load(id: string): Promise<Loaded | null> {
  if (!loaded.has(id)) {
    loaded.set(
      id,
      (async () => {
        const get = wasmUrls[`../../src-tauri/bundled-plugins/${id}.wasm`];
        if (!get) return null;
        const bytes = await (await fetch((await get()) as string)).arrayBuffer();
        const module = await WebAssembly.compile(bytes);
        const section = WebAssembly.Module.customSections(module, 'finora:manifest')[0];
        const manifest = JSON.parse(new TextDecoder().decode(section));
        return { module, manifest, size: bytes.byteLength };
      })()
    );
  }
  return loaded.get(id)!;
}

function info(id: string, l: Loaded): PluginInfo {
  const m = l.manifest;
  const permissions = ['storage', ...(m.permissions ?? []).filter((p: string) => p !== 'storage')] as PluginPermission[];
  const st = pluginState[id] ?? { enabled: false, granted: [] };
  const data = storage[id] ? JSON.stringify([...storage[id].entries()]).length : 0;
  return {
    id,
    name: m.name,
    description: m.description ?? null,
    author: m.author ?? null,
    version: m.version,
    api: m.api ?? 1,
    minAppVersion: m.minAppVersion ?? null,
    permissions,
    pages: (m.pages ?? []).map((p: any) => ({ id: p.id, title: p.title, icon: p.icon ?? 'puzzle' })),
    widgets: (m.widgets ?? []).map((p: any) => ({ id: p.id, title: p.title, icon: p.icon ?? 'puzzle' })),
    homepage: m.homepage ?? null,
    builtin: BUILTIN.includes(id),
    enabled: st.enabled,
    granted: st.granted,
    changed: false,
    needsApproval: false,
    size: l.size,
    dataSize: data
  };
}

async function plugins(): Promise<PluginInfo[]> {
  const out: PluginInfo[] = [];
  for (const id of BUILTIN) {
    const l = await load(id);
    if (l) out.push(info(id, l));
  }
  return out;
}

const names = (map: Record<string, string>, id: string | null, fallback: string | null) =>
  (id && map[id]) || fallback || id;

/** Finoras Funktionen für ein Plugin (wie src-tauri/src/plugins/host.rs). */
function host(id: string, method: string, p: any, categoryNames: Record<string, string>): unknown {
  const area = method.split('.')[0];
  const granted = pluginState[id]?.granted ?? [];
  if (method === 'log') return null;
  if (!granted.includes(area as PluginPermission)) throw { code: 'permission', message: `Recht ${area} fehlt` };
  const store = (storage[id] ??= new Map());
  const val = (r: Result) => r.value as any;
  const slim = (t: any) => ({
    id: t.id,
    accountId: t.accountId,
    date: t.bookingDate,
    amount: t.amount,
    currency: t.currency,
    counterparty: t.counterparty,
    purpose: t.purpose,
    categoryId: t.categoryId,
    note: t.note
  });
  const cats = () => val(ledgerMock('categories_list', {})) as any[];
  const nameLines = (lines: any[]) =>
    lines.map((l) => ({ ...l, name: l.categoryId ? names(categoryNames, l.categoryId, cats().find((c) => c.id === l.categoryId)?.name ?? null) : null }));
  switch (method) {
    case 'storage.get':
      return store.get(p.key) ?? null;
    case 'storage.set':
      if (p.value === null || p.value === undefined) store.delete(p.key);
      else store.set(p.key, structuredClone(p.value));
      return null;
    case 'storage.delete':
      return store.delete(p.key);
    case 'storage.list':
    case 'storage.entries': {
      const keys = [...store.keys()].filter((k) => k.startsWith(p.prefix ?? '')).sort();
      return method === 'storage.list' ? keys : keys.map((k) => ({ key: k, value: store.get(k) }));
    }
    case 'accounts.list':
      return val(ledgerMock('accounts_list', {})).map((a: any) => ({
        id: a.id,
        name: a.name,
        kind: a.kind,
        currency: a.currency,
        balance: a.balance,
        archived: a.archived,
        overdraftLimit: a.overdraftLimit
      }));
    case 'categories.list':
      return cats().map((c) => ({ id: c.id, parentId: c.parentId, name: names(categoryNames, c.id, c.name ?? c.builtinKey), kind: c.kind, color: c.color }));
    case 'transactions.query': {
      const page = val(ledgerMock('transactions_query', { filter: { ...p, limit: Math.min(p.limit ?? 200, 500) } }));
      return { items: page.items.map(slim), total: page.total, income: page.income, expense: page.expense };
    }
    case 'reports.get': {
      const r = val(reportsMock('report_get', { kind: p.kind ?? 'month', key: p.key }));
      return { ...r, largest: r.largest.map(slim), expenses: nameLines(r.expenses), income: nameLines(r.income) };
    }
    case 'budgets.list':
      return nameLines(val(planningMock('budgets_list', { month: p.month })));
    default:
      throw { code: 'unknown', message: method };
  }
}

/** Führt ein Plugin aus wie die Sandbox in Rust (frische Instanz je Aufruf). */
async function run(id: string, request: unknown, categoryNames: Record<string, string>): Promise<any> {
  const l = await load(id);
  if (!l) return fail('not_found', id);
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  let pending = new Uint8Array();
  let memory: WebAssembly.Memory | null = null;
  const view = (ptr: number, len: number) => new Uint8Array(memory!.buffer, ptr >>> 0, len >>> 0);
  const instance = await WebAssembly.instantiate(l.module, {
    finora: {
      host_call: (ptr: number, len: number) => {
        let reply: unknown;
        try {
          const req = JSON.parse(dec.decode(view(ptr, len).slice()));
          reply = { ok: host(id, req.method, req.params ?? {}, categoryNames) };
        } catch (e: any) {
          reply = { error: { code: e?.code ?? 'internal', message: String(e?.message ?? e) } };
        }
        pending = enc.encode(JSON.stringify(reply));
        return pending.length;
      },
      host_result: (ptr: number) => view(ptr, pending.length).set(pending)
    }
  });
  const exports = instance.exports as any;
  memory = exports.memory;
  const input = enc.encode(JSON.stringify(request));
  const ptr = exports.finora_alloc(input.length);
  view(ptr, input.length).set(input);
  const packed = BigInt.asUintN(64, BigInt(exports.finora_handle(ptr, input.length)));
  const out = view(Number(packed >> 32n), Number(packed & 0xffffffffn)).slice();
  const reply = JSON.parse(dec.decode(out));
  if (typeof reply.error === 'string') fail('plugin_failed', reply.error);
  return reply;
}

let seeded = false;

/** Beispieldaten für die Vorschau, über das Plugin selbst angelegt. */
async function seed() {
  if (seeded) return;
  seeded = true;
  const demo = params.get('demo') || params.get('plugins') === 'on';
  pluginState.verleihen = { enabled: !!demo, granted: demo ? ['storage'] : [] };
  pluginState.monatsabschluss = { enabled: !!demo, granted: demo ? ['storage', 'reports', 'budgets'] : [] };
  if (!demo) return;
  const day = (offset: number) => {
    const d = new Date(Date.now() + offset * 86_400_000);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };
  const entries = [
    { person: 'Anna', kind: 'lent', amount: 5000, date: day(-24), due: day(-3), note: 'Konzertkarten' },
    { person: 'Ben', kind: 'borrowed', amount: 2000, date: day(-6), due: day(14), note: 'Mittagessen' },
    { person: 'Clara', kind: 'lent', amount: 12000, date: day(-40), due: null, note: 'Umzugswagen' },
    { person: 'Clara', kind: 'got_back', amount: 4000, date: day(-10), due: null, note: null }
  ];
  for (const values of entries) {
    await run('verleihen', {
      kind: 'action',
      target: 'page:main',
      action: 'save',
      payload: 'new',
      values,
      state: { dialog: 'new' },
      context: { locale: 'de', today: day(0), appVersion }
    }, {}).catch(() => null);
  }
}

// ---------- Marketplace ----------

let marketDone = new Set<string>();

function market(config: Config): MarketSource[] {
  const items = (marketIndex.items as any[]).map((i) => {
    const installed = installedThemes.find((x) => x.id === i.id)?.version ?? null;
    return {
      ...i,
      repo: null,
      permissions: [],
      source: 'Paixent/finora',
      compatible: true,
      installed,
      update: false,
      description: i.description ?? null
    };
  });
  const sources: MarketSource[] = [{ repo: 'Paixent/finora', name: 'Finora', official: true, items, error: null }];
  for (const repo of config.marketplaceSources ?? []) {
    sources.push({ repo, name: null, official: false, items: [], error: 'not_found' });
  }
  return sources;
}

// ---------- Befehle ----------

export async function extensionsMock(cmd: string, args: Record<string, any>, config: Config): Promise<Result> {
  switch (cmd) {
    case 'themes_list':
      return { handled: true, value: allThemes() };
    case 'theme_check':
      return { handled: true, value: checkTheme(args.text) };
    case 'theme_check_file':
      return { handled: true, value: checkTheme(JSON.stringify({ ...generated, id: 'importiert', name: { de: 'Importiert' } })) };
    case 'theme_install': {
      const p = checkTheme(args.text);
      installedThemes = [...installedThemes.filter((x) => x.id !== p.theme.id), { ...p.theme, builtin: false }];
      return { handled: true, value: p.theme };
    }
    case 'theme_remove':
      installedThemes = installedThemes.filter((x) => x.id !== args.id);
      config.themes = config.themes.filter((x) => x !== args.id);
      if (!config.themes.length) config.themes = ['finora-rot'];
      config.theme = config.themes[0];
      return { handled: true, value: { ...config } };
    case 'theme_export':
    case 'locale_export':
      return { handled: true, value: null };
    case 'theme_prompt':
      return { handled: true, value: `You design colour themes for Finora …\n\nThe user's wish:\n${args.description}` };
    case 'theme_generate':
      await wait(1400);
      return { handled: true, value: checkTheme(JSON.stringify(generated)) };
    case 'locales_list':
      return { handled: true, value: installedLocales };
    case 'locale_check_file':
    case 'locale_check':
      return { handled: true, value: summary(demoLocale(args.code ?? 'fr', 'Français')) };
    case 'locale_install_file':
    case 'locale_install':
    case 'locale_generate': {
      const code = args.input?.code ?? args.code ?? 'fr';
      const name = args.input?.name ?? 'Français';
      if (cmd === 'locale_generate') await wait(2200);
      const l = demoLocale(code, name);
      const previous = installedLocales.find((x) => x.code === code)?.version ?? null;
      installedLocales = [...installedLocales.filter((x) => x.code !== code), l];
      return { handled: true, value: cmd === 'locale_generate' ? summary(l, previous) : l };
    }
    case 'locale_remove':
      installedLocales = installedLocales.filter((x) => x.code !== args.code);
      if (config.language === args.code) config.language = null;
      return { handled: true, value: { ...config } };
    case 'locale_prompt':
      return { handled: true, value: `You translate the user interface of Finora … (${args.name})` };
    case 'marketplace_load':
      await wait(500);
      return { handled: true, value: market(config) };
    case 'marketplace_install': {
      await wait(700);
      const item = (marketIndex.items as any[]).find((i) => i.id === args.id);
      if (!item) return fail('not_found', args.id);
      const file = (await import(`../../marketplace/themes/${args.id}.json`)).default as ThemeFile;
      const previous = installedThemes.find((x) => x.id === args.id)?.version ?? null;
      installedThemes = [...installedThemes.filter((x) => x.id !== args.id), { ...file, builtin: false }];
      marketDone.add(args.id);
      return { handled: true, value: { kind: 'theme', id: args.id, version: item.version, previous, plugin: null } };
    }
    case 'plugins_list':
      await seed();
      return { handled: true, value: await plugins() };
    case 'plugin_enable': {
      const l = await load(args.id);
      if (!l) return fail('not_found', args.id);
      pluginState[args.id] = { enabled: true, granted: info(args.id, l).permissions };
      return { handled: true, value: info(args.id, l) };
    }
    case 'plugin_disable': {
      const l = await load(args.id);
      if (!l) return fail('not_found', args.id);
      pluginState[args.id] = { ...(pluginState[args.id] ?? { granted: [] }), enabled: false };
      return { handled: true, value: info(args.id, l) };
    }
    case 'plugin_clear_data': {
      delete storage[args.id];
      const l = await load(args.id);
      return { handled: true, value: info(args.id, l!) };
    }
    case 'plugin_export_data':
      return { handled: true, value: storage[args.id]?.size ?? 0 };
    case 'plugin_install_file':
    case 'plugin_remove':
      return fail('plugin_format', 'In der Browser-Vorschau nicht möglich');
    case 'plugin_call': {
      await seed();
      const input = args.input;
      if (!pluginState[input.id]?.enabled) return fail('plugin_disabled', input.id);
      const today = new Date();
      const iso = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}-${String(today.getDate()).padStart(2, '0')}`;
      const request = {
        kind: input.kind,
        target: input.target,
        action: input.action ?? null,
        payload: input.payload ?? null,
        values: input.values ?? {},
        state: input.state ?? null,
        context: { locale: input.locale, today: iso, appVersion }
      };
      return { handled: true, value: await run(input.id, request, input.categoryNames ?? {}) };
    }
    default:
      return { handled: false };
  }
}
