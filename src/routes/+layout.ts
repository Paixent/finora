// Tauri hat keinen Server: SvelteKit läuft als Single-Page-App, jede Seite wird
// als leere Hülle vorgerendert (siehe https://v2.tauri.app/start/frontend/sveltekit/).
export const ssr = false;
export const prerender = true;
