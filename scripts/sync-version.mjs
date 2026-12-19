// Setzt die Versionsnummer überall gleich: package.json, Cargo.toml, Cargo.lock, tauri.conf.json.
// Aufruf: npm run version:sync -- 0.2.0
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const version = process.argv[2];

if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version ?? '')) {
  console.error('Bitte eine Version angeben, z. B.: npm run version:sync -- 0.2.0');
  process.exit(1);
}

function edit(file, fn) {
  const path = join(root, file);
  const before = readFileSync(path, 'utf8');
  const after = fn(before);
  if (after === before) {
    console.error(`Keine Änderung in ${file} – Muster nicht gefunden?`);
    process.exit(1);
  }
  writeFileSync(path, after);
  console.log(`✔ ${file}`);
}

edit('package.json', (s) => s.replace(/("version":\s*")[^"]+(")/, `$1${version}$2`));
edit('src-tauri/tauri.conf.json', (s) => s.replace(/("version":\s*")[^"]+(")/, `$1${version}$2`));
edit('src-tauri/Cargo.toml', (s) => s.replace(/(\[package\][\s\S]*?\nversion = ")[^"]+(")/, `$1${version}$2`));
edit('src-tauri/Cargo.lock', (s) => s.replace(/(name = "finora"\nversion = ")[^"]+(")/, `$1${version}$2`));
