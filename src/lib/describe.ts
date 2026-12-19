// Macht aus einem Logbuch-Eintrag (Aktionsschlüssel + Details) einen lesbaren Satz.
import { has, t } from './i18n/index.svelte';
import { category, categoryPath, formatDay, formatMoney, monthLabel } from './ledger.svelte';
import type { LogEntry } from './types';

const fieldKeys: Record<string, string> = {
  language: 'settings.language',
  appearance: 'settings.appearance',
  theme: 'settings.theme',
  autoUpdate: 'settings.autoUpdate',
  autoLockMinutes: 'settings.autoLock',
  authMode: 'settings.security.auth'
};

const aiFieldKeys: Record<string, string> = {
  enabled: 'settings.ai.enabled',
  provider: 'settings.ai.provider',
  models: 'settings.ai.model',
  ollamaUrl: 'settings.ai.ollamaUrl',
  claudeCodePath: 'settings.ai.claudeCodePath',
  sendAmounts: 'settings.ai.sendAmounts',
  hidePeople: 'settings.ai.hidePeople',
  privateNames: 'settings.ai.privateNames',
  learn: 'settings.ai.learn'
};

/** Kurzer Text zu einem KI-Fehlergrund, ohne die technische Meldung. */
function aiReason(reason: unknown): string {
  const key = `errors.ai.${reason}`;
  return has(key) ? t(key, { message: '' }).replace(/[:\s]+$/, '') : String(reason ?? '');
}

export function describe(entry: LogEntry): string {
  const d = (entry.details ?? {}) as Record<string, unknown>;
  const p: Record<string, string | number> = {};
  for (const [k, v] of Object.entries(d)) {
    p[k] = typeof v === 'object' ? JSON.stringify(v) : typeof v === 'number' ? v : String(v);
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
    case 'report.exported': {
      const period = String(d.period ?? '');
      p.format = d.format === 'xlsx' ? 'Excel' : String(d.format ?? '').toUpperCase();
      p.period = /^\d{4}-\d{2}$/.test(period) ? monthLabel(period) : period;
      break;
    }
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
    case 'ai.settings_changed':
      p.fields = (Array.isArray(d.fields) ? d.fields : [])
        .map((f) => (aiFieldKeys[f] ? t(aiFieldKeys[f]) : String(f)))
        .join(', ');
      break;
    case 'ai.key_saved':
    case 'ai.key_removed':
    case 'ai.request':
    case 'ai.failed':
    case 'ai.tested':
      if (d.provider) p.provider = t(`ai.providerShort.${d.provider}`);
      if (!d.model) p.model = t('settings.ai.model.default');
      if (d.reason) p.reason = aiReason(d.reason);
      if (entry.action === 'ai.tested' && d.ok === false) return t('log.ai.tested_failed', p);
      break;
    case 'transaction.created':
    case 'transaction.updated':
    case 'transaction.deleted':
      p.amount = formatMoney(Number(d.amount ?? 0));
      p.date = formatDay(String(d.date ?? ''));
      break;
    case 'contract.created':
    case 'contract.updated':
      p.amount = formatMoney(Number(d.amount ?? 0));
      if (has(`contracts.interval.${d.interval}`)) p.interval = t(`contracts.interval.${d.interval}`);
      if (has(`contracts.kind.${d.kind}`)) p.kind = t(`contracts.kind.${d.kind}`);
      break;
    case 'plan.created':
    case 'plan.updated':
      p.total = formatMoney(Number(d.total ?? 0));
      if (has(`plans.kind.${d.kind}`)) p.kind = t(`plans.kind.${d.kind}`);
      break;
    case 'budget.saved':
    case 'budget.deleted':
      p.category = category(String(d.category ?? '')) ? categoryPath(String(d.category)) : '–';
      p.amount = formatMoney(Number(d.amount ?? 0));
      break;
    case 'alert.dismissed':
      if (has(`alerts.kind.${d.kind}`)) p.kind = t(`alerts.kind.${d.kind}`);
      break;
    case 'goal.created':
    case 'goal.saved':
      if (has(`goals.kind.${d.kind}`)) p.kind = t(`goals.kind.${d.kind}`);
      break;
    case 'goal.entry': {
      const amount = Number(d.amount ?? 0);
      p.amount = formatMoney(Math.abs(amount));
      if (amount < 0) return t('log.goal.withdrawal', p);
      break;
    }
  }
  const key = `log.${entry.action}`;
  return has(key) ? t(key, p) : entry.action;
}

export function categoryName(category: string): string {
  const key = `logbook.category.${category}`;
  return has(key) ? t(key) : category;
}
