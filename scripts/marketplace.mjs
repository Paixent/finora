// Baut die offizielle Marketplace-Liste (marketplace/index.json) aus den Dateien in
// marketplace/: Prüfsumme, Größe, Name, Beschreibung und Vorschaufarben.
//   node scripts/marketplace.mjs          → index.json neu schreiben
//   node scripts/marketplace.mjs --check  → nur prüfen (für Tests und CI)
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../marketplace/', import.meta.url));
const RAW = 'https://raw.githubusercontent.com/Paixent/finora/main/marketplace';
const MIN_APP = '0.7.0';

/** Vorschaufarben wie in der App (src/lib/themes.svelte.ts → swatches). */
function colors(theme) {
  const src = { ...(theme.export ?? {}), ...(theme.pdf ?? {}), ...(theme.light ?? {}) };
  const out = [];
  for (const k of ['accent', 'bg', 'surface', 'chart-1', 'chart-2', 'ink']) {
    const v = src[k];
    if (v && /^#[0-9a-f]{6}$/i.test(v) && !out.includes(v)) out.push(v);
    if (out.length === 4) break;
  }
  return out;
}

export function buildIndex() {
  const items = [];
  for (const file of readdirSync(`${root}themes`).filter((f) => f.endsWith('.json')).sort()) {
    const bytes = readFileSync(`${root}themes/${file}`);
    const theme = JSON.parse(bytes.toString('utf8'));
    if (`${theme.id}.json` !== file) throw new Error(`${file}: id ${theme.id} passt nicht zum Dateinamen`);
    items.push({
      kind: 'theme',
      id: theme.id,
      version: theme.version,
      name: theme.name,
      description: theme.description,
      author: theme.author,
      url: `${RAW}/themes/${file}`,
      sha256: createHash('sha256').update(bytes).digest('hex'),
      size: bytes.length,
      minAppVersion: MIN_APP,
      colors: colors(theme)
    });
  }
  return {
    type: 'finora-marketplace',
    format: 1,
    name: 'Finora',
    items
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const next = `${JSON.stringify(buildIndex(), null, 2)}\n`;
  const path = `${root}index.json`;
  if (process.argv.includes('--check')) {
    const current = readFileSync(path, 'utf8');
    if (current !== next) {
      console.error('marketplace/index.json ist veraltet: npm run marketplace');
      process.exit(1);
    }
    console.log('marketplace/index.json ist aktuell');
  } else {
    writeFileSync(path, next);
    console.log(`marketplace/index.json: ${JSON.parse(next).items.length} Einträge`);
  }
}
