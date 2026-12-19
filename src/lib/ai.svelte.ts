// KI-Modus: Einstellungen für alle Seiten und kleine Helfer.
import { api } from './api';
import { t } from './i18n/index.svelte';
import { categoryPath, ledger } from './ledger.svelte';
import type { AiProvider, AiSettingsView } from './types';

export const aiProviders: AiProvider[] = ['claude', 'claude_code', 'openai', 'gemini', 'mistral', 'ollama'];

/** Modellvorschläge je Anbieter (frei eintragbar, leer = Standard). */
export const aiModelSuggestions: Record<AiProvider, string[]> = {
  claude: ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5-5'],
  claude_code: ['opus', 'sonnet', 'haiku'],
  openai: ['gpt-6-luna', 'gpt-5.4-mini'],
  gemini: ['gemini-3.6-flash', 'gemini-3.1-pro-preview'],
  mistral: ['mistral-large-latest', 'mistral-small-latest'],
  ollama: []
};

/** Wo man einen API-Schlüssel bekommt. */
export const aiKeyLinks: Partial<Record<AiProvider, string>> = {
  claude: 'https://platform.claude.com/settings/keys',
  openai: 'https://platform.openai.com/api-keys',
  gemini: 'https://aistudio.google.com/apikey',
  mistral: 'https://console.mistral.ai/api-keys'
};

export const ai = $state({ view: null as AiSettingsView | null });

export async function loadAi() {
  ai.view = await api.aiSettings().catch(() => null);
}

export function needsKey(p: AiProvider): boolean {
  return p === 'claude' || p === 'openai' || p === 'gemini' || p === 'mistral';
}

/** Langer Name für die Auswahl, z. B. „Claude (API von Anthropic)“. */
export function providerName(p: AiProvider): string {
  return t(`ai.provider.${p}`);
}

/** Kurzer Name für Sätze, z. B. „Claude“. */
export function providerShort(p: AiProvider): string {
  return t(`ai.providerShort.${p}`);
}

/** KI-Modus an und der Anbieter grundsätzlich nutzbar? */
export function aiReady(): boolean {
  const v = ai.view;
  if (!v?.settings.enabled) return false;
  const p = v.settings.provider;
  return !needsKey(p) || !!v.keys[p];
}

/** Anzeigenamen aller Kategorien für die Anfrage („Wohnen › Miete“). */
export function categoryLabels(): Record<string, string> {
  return Object.fromEntries(ledger.categories.map((c) => [c.id, categoryPath(c.id)]));
}
