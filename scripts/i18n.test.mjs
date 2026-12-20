// Prüft die Sprachdateien: gleiche Schlüssel wie Englisch und gleiche Platzhalter.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

const dir = new URL('../src/lib/i18n/locales/', import.meta.url);
const load = (f) => JSON.parse(readFileSync(new URL(f, dir), 'utf8'));
const base = load('en.json');
const placeholders = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

for (const file of readdirSync(dir).filter((f) => f.endsWith('.json') && f !== 'en.json')) {
  test(`${file} hat dieselben Schlüssel wie en.json`, () => {
    const dict = load(file);
    assert.deepEqual(Object.keys(dict).sort(), Object.keys(base).sort());
  });

  test(`${file} nutzt dieselben Platzhalter wie en.json`, () => {
    const dict = load(file);
    for (const [key, value] of Object.entries(base)) {
      assert.deepEqual(placeholders(dict[key] ?? ''), placeholders(value), `Platzhalter in ${key}`);
    }
  });
}

test('Alle im Code benutzten festen Schlüssel existieren', () => {
  const src = new URL('../src/', import.meta.url);
  const files = readdirSync(src, { recursive: true }).filter((f) => /\.(svelte|ts)$/.test(f));
  const missing = [];
  for (const f of files) {
    const text = readFileSync(new URL(f, src), 'utf8');
    for (const m of text.matchAll(/\bt\('([a-zA-Z0-9_.-]+)'/g)) {
      if (!(m[1] in base)) missing.push(`${f}: ${m[1]}`);
    }
  }
  assert.deepEqual(missing, []);
});

test('Alle Standard-Kategorien haben einen Namen', () => {
  const defaults = JSON.parse(readFileSync(new URL('../src/lib/ledger/defaults.json', import.meta.url), 'utf8'));
  const keys = defaults.categories.flatMap((c) => [c.key, ...(c.children ?? [])]);
  assert.deepEqual(keys.filter((k) => !(`category.${k}` in base)), []);
});

test('Einzahl-Varianten (.one) haben einen Grundtext', () => {
  const orphans = Object.keys(base).filter((k) => k.endsWith('.one') && !(k.slice(0, -4) in base));
  assert.deepEqual(orphans, []);
});

test('KI: Texte für alle Anbieter, Fehlergründe und Stufen', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const sources = readdirSync(rust, { recursive: true })
    .filter((f) => f.endsWith('.rs'))
    .map((f) => readFileSync(new URL(f, rust), 'utf8'));
  const settings = readFileSync(new URL('ai/settings.rs', rust), 'utf8');
  const asStr = settings.slice(settings.indexOf('fn as_str'), settings.indexOf('fn default_model'));
  const providers = [...asStr.matchAll(/Self::\w+ => "([a-z_]+)"/g)].map((m) => m[1]);
  assert.ok(providers.length >= 5, 'Anbieter in settings.rs gefunden');
  const reasons = new Set(sources.flatMap((s) => [...s.matchAll(/\b(?:ai|Ai)\(\s*"([a-z_]+)"/g)].map((m) => m[1])));
  assert.ok(reasons.size >= 10, 'Fehlergründe im Rust-Kern gefunden');
  const keys = [
    ...providers.flatMap((p) => [`ai.provider.${p}`, `ai.providerShort.${p}`, `settings.ai.about.${p}`, `settings.ai.model.info.${p}`]),
    ...[...reasons].map((r) => `errors.ai.${r}`),
    ...['high', 'medium', 'low'].map((c) => `ai.conf.${c}`),
    ...['counterparty', 'purpose'].map((f) => `ai.review.rule.${f}`)
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});

test('Verträge: Texte für alle Rhythmen, Arten, Fristen, Fehler und Logbuch-Einträge', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const read = (f) => readFileSync(new URL(f, rust), 'utf8');
  // Werte aus den as_str-Funktionen der Rust-Enums
  const values = (file, from) => {
    const text = read(file);
    const start = text.indexOf(from);
    const body = text.slice(start, text.indexOf('\n    }\n', start));
    return [...body.matchAll(/Self::\w+ => "([a-z_]+)"/g)].map((m) => m[1]);
  };
  const intervals = values('ledger/recurring.rs', 'impl Interval');
  const kinds = values('ledger/recurring.rs', 'impl ContractKind');
  const plans = values('ledger/plans.rs', 'impl PlanKind');
  const units = values('ledger/contracts.rs', 'impl NoticeUnit');
  assert.equal(intervals.length, 6, 'Rhythmen in recurring.rs gefunden');
  assert.equal(kinds.length, 7, 'Vertragsarten in recurring.rs gefunden');
  assert.equal(plans.length, 3, 'Ratenarten in plans.rs gefunden');
  assert.equal(units.length, 3, 'Fristeinheiten in contracts.rs gefunden');
  const fields = new Set(
    ['ledger/contracts.rs', 'ledger/plans.rs', 'ledger/recurring.rs'].flatMap((f) =>
      [...read(f).matchAll(/Invalid\("([a-z_]+)"\)/g)].map((m) => m[1])
    )
  );
  const actions = [...read('commands/commitments.rs').matchAll(/"((?:contract|plan)\.[a-z_]+)"/g)].map((m) => m[1]);
  assert.ok(actions.length >= 8, 'Logbuch-Aktionen in commitments.rs gefunden');
  const keys = [
    ...intervals.map((i) => `contracts.interval.${i}`),
    ...kinds.map((k) => `contracts.kind.${k}`),
    ...plans.map((k) => `plans.kind.${k}`),
    ...units.map((u) => `contracts.notice.${u}`),
    ...[...fields].map((f) => `errors.invalid.${f}`),
    ...actions.map((a) => `log.${a}`),
    'logbook.category.contracts'
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});

test('Planung: Texte für Hinweise, Stufen, Budget-Ampel, Fehler und Logbuch-Einträge', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const read = (f) => readFileSync(new URL(f, rust), 'utf8');
  // Varianten der serde-Enums (snake_case)
  const variants = (file, name) => {
    const text = read(file);
    const start = text.indexOf(`pub enum ${name}`);
    const body = text.slice(text.indexOf('{', start) + 1, text.indexOf('}', start));
    return [...body.matchAll(/^\s*([A-Z]\w*),?$/gm)].map((m) => m[1].replace(/(?<!^)([A-Z])/g, '_$1').toLowerCase());
  };
  const kinds = variants('ledger/alerts.rs', 'Kind');
  const levels = variants('ledger/alerts.rs', 'Level');
  const status = variants('ledger/budgets.rs', 'Status');
  assert.equal(kinds.length, 6, 'Arten in alerts.rs gefunden');
  assert.equal(levels.length, 3, 'Stufen in alerts.rs gefunden');
  assert.equal(status.length, 3, 'Ampel in budgets.rs gefunden');
  const fields = new Set(
    ['ledger/budgets.rs', 'ledger/forecast.rs', 'ledger/alerts.rs', 'ledger/accounts.rs'].flatMap((f) =>
      [...read(f).matchAll(/Invalid\("([a-z_]+)"\)/g)].map((m) => m[1])
    )
  );
  const actions = [...read('commands/planning.rs').matchAll(/"((?:budget|alert)\.[a-z_]+)"/g)].map((m) => m[1]);
  assert.ok(actions.length >= 4, 'Logbuch-Aktionen in planning.rs gefunden');
  const keys = [
    ...kinds.map((k) => `alerts.kind.${k}`),
    ...levels.map((l) => `alerts.level.${l}`),
    ...status.map((s) => `budgets.status.${s}`),
    ...[...fields].map((f) => `errors.invalid.${f}`),
    ...actions.map((a) => `log.${a}`),
    'logbook.category.planning'
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});

test('Sparen & Vermögen: Texte für Arten, Stände, Fehler und Logbuch-Einträge', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const read = (f) => readFileSync(new URL(f, rust), 'utf8');
  const variants = (file, name) => {
    const text = read(file);
    const start = text.indexOf(`pub enum ${name}`);
    const body = text.slice(text.indexOf('{', start) + 1, text.indexOf('}', start));
    return [...body.matchAll(/^\s*([A-Z]\w*),?$/gm)].map((m) => m[1].replace(/(?<!^)([A-Z])/g, '_$1').toLowerCase());
  };
  const kinds = variants('ledger/goals.rs', 'GoalKind');
  const status = variants('ledger/goals.rs', 'GoalStatus');
  assert.equal(kinds.length, 3, 'Arten in goals.rs gefunden');
  assert.equal(status.length, 5, 'Stände in goals.rs gefunden');
  const fields = new Set(
    ['ledger/goals.rs', 'ledger/networth.rs', 'ledger/retirement.rs'].flatMap((f) =>
      [...read(f).matchAll(/Invalid\("([a-z_]+)"\)/g)].map((m) => m[1])
    )
  );
  assert.ok(fields.size >= 8, 'Fehlerfelder gefunden');
  const actions = [...read('commands/wealth.rs').matchAll(/"((?:goal|retirement)\.[a-z_]+)"/g)].map((m) => m[1]);
  assert.ok(actions.length >= 6, 'Logbuch-Aktionen in wealth.rs gefunden');
  const keys = [
    ...kinds.flatMap((k) => [`goals.kind.${k}`, `goals.kind.${k}.hint`, `goals.placeholder.${k}`]),
    ...status.map((s) => `goals.status.${s}`),
    ...[...fields].map((f) => `errors.invalid.${f}`),
    ...actions.map((a) => `log.${a}`),
    'log.goal.withdrawal',
    'logbook.category.wealth'
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});

test('Berichte und Export: Texte für Vorlagen, Fehler und Logbuch-Einträge', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const read = (f) => readFileSync(new URL(f, rust), 'utf8');
  // Nur der Code vor den Tests (die prüfen auch absichtlich fehlende Texte)
  const exportFiles = ['export/mod.rs', 'export/pdf.rs', 'export/xlsx.rs']
    .map((f) => read(f).split('#[cfg(test)]')[0])
    .join('\n');
  // f.tr("…"), f.tr_with("…", …) und tr(if … { "a" } else { "b" }, …)
  const labels = new Set([
    ...[...exportFiles.matchAll(/\btr(?:_with)?\(\s*"([a-z_.]+)"/g)].map((m) => m[1]),
    ...[...exportFiles.matchAll(/\btr(?:_with)?\(\s*if [^{]+\{\s*"([a-z_.]+)"\s*\}\s*else\s*\{\s*"([a-z_.]+)"\s*\}/g)].flatMap(
      (m) => [m[1], m[2]]
    )
  ]);
  assert.ok(labels.size >= 40, 'Texte in export/*.rs gefunden');
  const fields = new Set(
    ['ledger/reports.rs', 'export/mod.rs', 'commands/reports.rs'].flatMap((f) =>
      [...read(f).matchAll(/Invalid\("([a-z_]+)"\)/g)].map((m) => m[1])
    )
  );
  const actions = [...read('commands/reports.rs').matchAll(/"(report\.[a-z_]+)"/g)].map((m) => m[1]);
  assert.ok(actions.length >= 1, 'Logbuch-Aktionen in reports.rs gefunden');
  const keys = [
    ...[...labels].map((l) => `export.${l}`),
    ...[...fields].map((f) => `errors.invalid.${f}`),
    ...actions.map((a) => `log.${a}`),
    'logbook.category.reports'
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});

test('Erweiterungen: Texte für Fehlergründe, Rechte, Arten und Logbuch-Einträge', () => {
  const rust = new URL('../src-tauri/src/', import.meta.url);
  const read = (f) => readFileSync(new URL(f, rust), 'utf8');
  const files = readdirSync(rust, { recursive: true })
    .filter((f) => /^(extensions|plugins|commands)[/\\].*\.rs$/.test(f))
    .map((f) => read(f).split('#[cfg(test)]')[0]);
  const code = files.join('\n');
  // ext("grund", …), auch über mehrere Zeilen, und Extension("grund", …)
  const reasons = new Set([
    ...[...code.matchAll(/\b(?:ext|Extension)\(\s*"([a-z_]+)"/g)].map((m) => m[1]),
    ...[...read('plugins/mod.rs').matchAll(/"(plugin_(?:changed|approval|disabled))"/g)].map((m) => m[1])
  ]);
  assert.ok(reasons.size >= 30, 'Fehlergründe in extensions/ und plugins/ gefunden');
  const manifest = read('plugins/manifest.rs');
  const perms = [...manifest.slice(manifest.indexOf('= [', manifest.indexOf('PERMISSIONS'))).split(']')[0].matchAll(/"([a-z]+)"/g)].map((m) => m[1]);
  assert.ok(perms.length >= 6, 'Rechte in manifest.rs gefunden');
  const fields = new Set(
    ['commands/extensions.rs', 'commands/plugins.rs'].flatMap((f) => [...read(f).matchAll(/Invalid\("([a-z_]+)"\)/g)].map((m) => m[1]))
  );
  const actions = new Set(
    ['commands/extensions.rs', 'commands/plugins.rs'].flatMap((f) =>
      [...read(f).split('#[cfg(test)]')[0].matchAll(/"((?:theme|locale|marketplace|plugin)\.[a-z_]+)"/g)].map((m) => m[1])
    )
  );
  assert.ok(actions.size >= 15, 'Logbuch-Aktionen gefunden');
  const keys = [
    ...[...reasons].map((r) => `errors.extension.${r}`),
    ...perms.flatMap((p) => [`plugins.perm.${p}`, `plugins.perm.${p}.text`]),
    ...[...fields].map((f) => `errors.invalid.${f}`),
    ...[...actions].map((a) => `log.${a}`),
    ...['theme', 'language', 'plugin'].flatMap((k) => [`market.kind.${k}`, `market.kind.${k}.one`]),
    ...['light', 'dark', 'export', 'pdf', 'excel'].map((a) => `themes.area.${a}`),
    ...['themes', 'languages', 'plugins', 'marketplace'].flatMap((x) => [`ext.tab.${x}`, `ext.lead.${x}`]),
    'logbook.category.extensions',
    'logbook.category.plugins',
    'nav.extensions'
  ];
  assert.deepEqual(keys.filter((k) => !(k in base)), []);
});
