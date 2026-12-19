// Macht aus einem Logbuch-Eintrag (Aktionsschlüssel + Details) einen lesbaren Satz.
import { has, t } from './i18n/index.svelte';
import { category, categoryPath, formatDay, formatMoney } from './ledger.svelte';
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
    case 'category.created':
    case 'category.updated':
    case 'category.deleted':
      // Standard-Kategorien haben keinen eigenen Namen, nur einen Schlüssel.
      if (!d.name && d.key) p.name = t(`category.${d.key}`);
      break;
    case 'rule.created':
    case 'rule.updated':
      // Gelöschte Kategorien sind nicht mehr bekannt.
      p.category = category(String(d.category ?? '')) ? categoryPath(String(d.category)) : '–';
      break;
    case 'transaction.created':
    case 'transaction.updated':
    case 'transaction.deleted':
      p.amount = formatMoney(Number(d.amount ?? 0));
      p.date = formatDay(String(d.date ?? ''));
      break;
  }
  const key = `log.${entry.action}`;
  return has(key) ? t(key, p) : entry.action;
}

export function categoryName(category: string): string {
  const key = `logbook.category.${category}`;
  return has(key) ? t(key) : category;
}
