// Tauri hat keinen Node-Server: adapter-static erzeugt fertige HTML-Dateien
// (jede Seite als vorgerenderte Hülle, siehe src/routes/+layout.ts).
// Mehr dazu: https://v2.tauri.app/start/frontend/sveltekit/
import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter()
  }
};

export default config;
