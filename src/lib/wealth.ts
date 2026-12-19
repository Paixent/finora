// Sparziele, Vermögen und Altersvorsorge: Texte für Arten und Stände.
import { t } from './i18n/index.svelte';
import { formatDay, formatMoney, monthLabel } from './ledger.svelte';
import type { Goal, GoalKind, GoalStatus } from './types';

export const goalKinds: GoalKind[] = ['goal', 'reserve', 'emergency'];

export const goalKindName = (k: GoalKind) => t(`goals.kind.${k}`);

export const goalStatusIcon: Record<GoalStatus, string> = {
  done: 'check',
  reached: 'check',
  on_track: 'trend',
  behind: 'alert',
  open: 'info'
};

/** Kurzer Stand unter dem Balken, z. B. „Mit 200 € im Monat erreicht im Mai 2027“. */
export function goalLine(g: Goal): string {
  const month = (m: string | null) => (m ? monthLabel(m) : '');
  switch (g.status) {
    case 'done':
      return t('goals.line.done', { date: formatDay(g.doneAt) });
    case 'reached':
      return t('goals.line.reached');
    case 'on_track':
      return t('goals.line.onTrack', { amount: formatMoney(g.monthly ?? 0), month: month(g.projected) });
    case 'behind':
      if (g.projected && g.neededMonthly !== null) {
        return t('goals.line.late', { month: month(g.projected), amount: formatMoney(g.neededMonthly) });
      }
      if (g.neededMonthly !== null) {
        return g.monthsLeft && g.monthsLeft > 0
          ? t('goals.line.needed', { amount: formatMoney(g.neededMonthly), count: g.monthsLeft })
          : t('goals.line.overdue', { amount: formatMoney(g.remaining ?? 0) });
      }
      return t('goals.line.noPlan');
    case 'open':
      if (g.monthly) return t('goals.line.rate', { amount: formatMoney(g.monthly) });
      return g.targetAmount ? t('goals.line.noPlan') : t('goals.line.reserve');
  }
}

/** Wie die Statusmarke heißt, z. B. „Im Plan“. */
export const goalStatusName = (s: GoalStatus) => t(`goals.status.${s}`);
