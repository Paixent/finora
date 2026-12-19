// Macht aus einem Logbuch-Eintrag (Aktionsschlüssel + Details) einen lesbaren Satz.
import { has, t } from './i18n/index.svelte';
import type { LogEntry } from './types';

const fieldKeys: Record<string, string> = {
  language: 'settings.language',
  appearance: 'settings.appearance',
  theme: 'settings.theme',
  autoUpdate: 'settings.autoUpdate',
  autoLockMinutes: 'settings.autoLock',
  authMode: 'settings.security.auth'
};

export function describe(entry: LogEntry): string {
  const d = (entry.details ?? {}) as Record<string, unknown>;
  const p: Record<string, string | number> = {};
  for (const [k, v] of Object.entries(d)) {
    p[k] = typeof v === 'object' ? JSON.stringify(v) : String(v);
  }
  switch (entry.action) {
    case 'security.unlocked':
      p.method = t(`auth.method.${d.method}`);
      break;
    case 'security.unlock_failed': {
      const reason = String(d.reason ?? 'other');
      p.reason = has(`log.reason.${reason}`) ? t(`log.reason.${reason}`) : reason;
      break;
    }
    case 'security.locked':
      p.reason = has(`log.lockReason.${d.reason}`) ? t(`log.lockReason.${d.reason}`) : String(d.reason);
      break;
    case 'settings.changed':
      p.fields = (Array.isArray(d.fields) ? d.fields : [])
        .map((f) => (fieldKeys[f] ? t(fieldKeys[f]) : String(f)))
        .join(', ');
      break;
    case 'update.failed':
      if (d.phase === 'check') return t('log.update.checkFailed');
      break;
    case 'logbook.exported':
      p.format = String(d.format ?? '').toUpperCase();
      break;
  }
  const key = `log.${entry.action}`;
  return has(key) ? t(key, p) : entry.action;
}

export function categoryName(category: string): string {
  const key = `logbook.category.${category}`;
  return has(key) ? t(key) : category;
}
