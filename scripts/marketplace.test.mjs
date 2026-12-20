// Prüft die offizielle Marketplace-Liste und die mitgelieferten Themes.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { buildIndex } from './marketplace.mjs';

const read = (p) => readFileSync(new URL(`../${p}`, import.meta.url));

test('index.json passt zu den Dateien (sonst: npm run marketplace)', () => {
  const index = JSON.parse(read('marketplace/index.json').toString('utf8'));
  assert.deepEqual(index, buildIndex());
  for (const item of index.items) {
    const file = item.url.split('/marketplace/')[1];
    const bytes = read(`marketplace/${file}`);
    assert.equal(createHash('sha256').update(bytes).digest('hex'), item.sha256, item.id);
  }
});

test('keine Kennung doppelt mit einem mitgelieferten Theme', () => {
  const builtin = readdirSync(new URL('../src/lib/themes/', import.meta.url)).map((f) => f.replace('.json', ''));
  for (const item of buildIndex().items) assert.ok(!builtin.includes(item.id), item.id);
});

test('Grundfarben in app.css entsprechen Finora Rot', () => {
  const css = read('src/app.css').toString('utf8');
  const rot = JSON.parse(read('src/lib/themes/finora-rot.json').toString('utf8'));
  for (const mode of ['light', 'dark']) {
    const block = css.match(new RegExp(`:root\\[data-mode='${mode}'\\] \\{([^}]*)\\}`))?.[1] ?? '';
    for (const [key, value] of Object.entries(rot[mode])) {
      const m = block.match(new RegExp(`--${key}:\\s*([^;]+);`));
      assert.ok(m, `${mode}: --${key} fehlt in app.css`);
      assert.equal(m[1].trim().toLowerCase(), value, `${mode}: --${key}`);
    }
  }
});
