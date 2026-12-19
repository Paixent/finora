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
