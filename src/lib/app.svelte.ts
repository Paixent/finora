// Zentraler Zustand der Oberfläche.
import { api, asApiError, onUpdateStatus } from './api';
import { has, setLocale, t } from './i18n/index.svelte';
import { loadThemesAndLocales } from './extensions.svelte';
import { applyThemes } from './themes.svelte';
import type { ApiError, Config, Status, UpdateStatus } from './types';

export const app = $state({
  booting: true,
  status: null as Status | null,
  update: null as UpdateStatus | null,
  updateDismissed: false,
  fatal: null as ApiError | null,
  /** Beim Start einmal automatisch nach Windows Hello / Touch ID fragen. */
  autoPrompt: true
});

export function applyConfig(config: Config) {
  setLocale(config.language);
  applyThemes(config.themes?.length ? config.themes : [config.theme], config.appearance);
}

export async function refreshStatus() {
  const status = await api.status();
  app.status = status;
  applyConfig(status.config);
  return status;
}

let updateListening = false;

export async function boot() {
  try {
    // Installierte Themes und Sprachen braucht schon der Sperrbildschirm.
    await loadThemesAndLocales();
    await refreshStatus();
    if (!updateListening) {
      updateListening = true;
      await onUpdateStatus((s) => {
        app.update = s;
        if (s.stage === 'available' || s.stage === 'error') app.updateDismissed = false;
      });
      // Beim Start nach Updates suchen. Ob automatisch installiert wird, entscheidet die Einstellung.
      await api.checkForUpdates();
    }
  } catch (e) {
    app.fatal = asApiError(e);
  } finally {
    app.booting = false;
  }
}

export async function saveConfig(next: Config) {
  const saved = await api.setConfig(next);
  if (app.status) app.status.config = saved;
  applyConfig(saved);
  return saved;
}

/** Name der Anmeldemethode in der aktuellen Sprache, z. B. „Windows Hello“. */
export function methodName(): string {
  const s = app.status;
  if (!s) return '';
  if (s.config.authMode === 'none') return t('auth.method.none');
  return t(`auth.method.${s.auth.method}`);
}

/** Text für den Systemdialog (unterscheidet sich zwischen Windows und macOS). */
export function authReason(kind: 'unlock' | 'setup'): string {
  const os = app.status?.platform === 'macos' ? 'macos' : 'windows';
  return t(`auth.reason.${kind}.${os}`);
}

/** Fehlermeldung in der aktuellen Sprache. */
export function errorText(e: unknown): string {
  const err = asApiError(e);
  // Mit Detail genauer, z. B. errors.invalid.iban statt errors.invalid.
  const specific = err.detail ? `errors.${err.code}.${err.detail}` : null;
  const key = specific && has(specific) ? specific : `errors.${err.code}`;
  const translated = t(key, { method: methodName(), message: err.message });
  return translated === key ? t('errors.generic', { message: err.message }) : translated;
}
