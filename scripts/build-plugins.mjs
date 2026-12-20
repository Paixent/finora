// Baut die mitgelieferten Plugins (plugins/) zu WebAssembly und legt sie dort ab,
// wo der Rust-Kern sie einbindet (src-tauri/bundled-plugins/). Voraussetzung:
// rustup target add wasm32-unknown-unknown
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const plugins = ['verleihen', 'monatsabschluss'];
const target = 'wasm32-unknown-unknown';

try {
  execFileSync(
    'cargo',
    ['build', '--release', '--target', target, '--manifest-path', 'plugins/Cargo.toml', ...plugins.flatMap((p) => ['-p', p])],
    { cwd: root, stdio: 'inherit', env: { ...process.env, RUSTFLAGS: `--remap-path-prefix=${root}=.` } }
  );
} catch {
  console.error(`\nPlugins konnten nicht gebaut werden. Fehlt das Ziel? rustup target add ${target}`);
  process.exit(1);
}

const out = new URL('../src-tauri/bundled-plugins/', import.meta.url);
mkdirSync(out, { recursive: true });
for (const p of plugins) {
  const src = new URL(`../plugins/target/${target}/release/${p}.wasm`, import.meta.url);
  copyFileSync(src, new URL(`${p}.wasm`, out));
  console.log(`${p}.wasm  ${(statSync(src).size / 1024).toFixed(0)} KB`);
}
