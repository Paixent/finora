// Verbindung zum Rust-Kern. Im Browser (npm run dev ohne Tauri) springt eine
// Attrappe ein, damit sich die Oberfläche auch ohne Desktop-App ansehen lässt.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  ApiError,
  Config,
  Level,
  LogFilter,
  LogPage,
  SecurityInfo,
  Status,
  UpdateStatus
} from './types';

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  if (import.meta.env.DEV) {
    const { mockInvoke } = await import('./mock');
    return mockInvoke(cmd, args) as Promise<T>;
  }
  throw { code: 'other', message: 'Finora läuft nicht als Desktop-App' } satisfies ApiError;
}

export function asApiError(e: unknown): ApiError {
  if (e && typeof e === 'object' && 'code' in e) return e as ApiError;
  return { code: 'other', message: String(e) };
}

export const api = {
  status: () => call<Status>('app_status'),
  setupVault: (reason: string, useSystemAuth: boolean) =>
    call<{ recoveryKey: string }>('setup_vault', { reason, useSystemAuth }),
  unlock: (reason: string) => call<void>('unlock', { reason }),
  unlockWithRecovery: (code: string) => call<void>('unlock_with_recovery', { code }),
  lock: (reason: 'manual' | 'auto' = 'manual') => call<void>('lock', { reason }),
  resetVault: () => call<string>('reset_vault'),
  getConfig: () => call<Config>('get_config'),
  setConfig: (config: Config) => call<Config>('set_config', { config }),
  securityInfo: () => call<SecurityInfo>('security_info'),
  logbookQuery: (filter: LogFilter) => call<LogPage>('logbook_query', { filter }),
  logbookCategories: () => call<string[]>('logbook_categories'),
  logbookExport: (path: string, format: 'csv' | 'json', filter: LogFilter) =>
    call<number>('logbook_export', { path, format, filter }),
  saveRecoveryFile: (path: string, contents: string) =>
    call<void>('save_recovery_file', { file: { path, contents } }),
  logEvent: (level: Level, category: string, action: string, details?: Record<string, unknown>) =>
    call<void>('log_event', { level, category, action, details }),
  checkForUpdates: (install?: boolean) => call<void>('check_for_updates', { install })
};

export async function onUpdateStatus(cb: (s: UpdateStatus) => void): Promise<UnlistenFn> {
  if (inTauri) return listen<UpdateStatus>('finora://update', (e) => cb(e.payload));
  if (import.meta.env.DEV) {
    const { mockOnUpdate } = await import('./mock');
    return mockOnUpdate(cb);
  }
  return () => {};
}

/** Speichern-Dialog; im Browser gibt es nur einen Platzhalterpfad. */
export async function chooseSavePath(defaultPath: string, filterName: string, extensions: string[]) {
  if (!inTauri) return import.meta.env.DEV ? `/tmp/${defaultPath}` : null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  return save({ defaultPath, filters: [{ name: filterName, extensions }] });
}
