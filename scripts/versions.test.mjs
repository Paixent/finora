// Prüft, dass alle Versionsnummern übereinstimmen (sonst bricht der Updater).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (p) => readFileSync(new URL(`../${p}`, import.meta.url), 'utf8');

test('Versionen in package.json, Cargo.toml und tauri.conf.json sind gleich', () => {
  const pkg = JSON.parse(read('package.json')).version;
  const conf = JSON.parse(read('src-tauri/tauri.conf.json')).version;
  const cargo = read('src-tauri/Cargo.toml').match(/\[package\][\s\S]*?\nversion = "([^"]+)"/)[1];
  assert.equal(conf, pkg);
  assert.equal(cargo, pkg);
});

test('Updater ist eingerichtet', () => {
  const conf = JSON.parse(read('src-tauri/tauri.conf.json'));
  assert.ok(conf.bundle.createUpdaterArtifacts, 'createUpdaterArtifacts muss an sein');
  assert.ok(conf.plugins.updater.pubkey.length > 40, 'öffentlicher Schlüssel fehlt');
  assert.match(conf.plugins.updater.endpoints[0], /^https:\/\/github\.com\/Paixent\/finora\/releases\/latest\/download\/latest\.json$/);
});
