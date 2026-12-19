// Nur für die Entwicklung im Browser: ahmt die KI-Zuordnung nach, ohne etwas zu senden.
// URL-Parameter: ?ai=claude|claude_code|openai|gemini|mistral|ollama schaltet sie ein.
import { ledgerMock, ledgerTxs, markAi } from './mock-ledger';
import type {
  AiItem,
  AiPreview,
  AiProvider,
  AiSettings,
  AiSettingsView,
  AiSuggestion,
  RuleInput,
  Transaction
} from './types';

const params = new URLSearchParams(location.search);
const chosen = params.get('ai') as AiProvider | null;

const defaultModels: Record<AiProvider, string> = {
  claude: 'claude-opus-5-5',
  claude_code: '',
  openai: 'gpt-6-luna',
  gemini: 'gemini-3.6-flash',
  mistral: 'mistral-large-latest',
  ollama: ''
};
const needsKey = (p: AiProvider) => p !== 'claude_code' && p !== 'ollama';

let settings: AiSettings = {
  enabled: !!chosen,
  provider: chosen ?? 'claude',
  models: {},
  ollamaUrl: 'http://127.0.0.1:11434',
  claudeCodePath: '',
  sendAmounts: true,
  hidePeople: true,
  privateNames: [],
  learn: true
};
const keys: Partial<Record<AiProvider, string>> = chosen && needsKey(chosen) ? { [chosen]: '…x7Qa' } : {};

const view = (): AiSettingsView => ({ settings, keys: { ...keys }, defaultModels });
const fail = (reason: string, message = '') => {
  throw { code: 'ai', message, detail: reason };
};
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

// Was die „KI“ hier vorschlägt: Stichwort → Kategorie, Sicherheit, Regel.
const guesses: { match: RegExp; category: string; confidence: AiSuggestion['confidence']; rule: boolean }[] = [
  { match: /kino/i, category: 'b-going_out', confidence: 'high', rule: true },
  { match: /bäckerei|baeckerei/i, category: 'b-groceries', confidence: 'medium', rule: true },
  { match: /geldautomat|bargeld/i, category: 'b-cash', confidence: 'high', rule: true },
  { match: /zinsen/i, category: 'b-interest', confidence: 'high', rule: false },
  { match: /\[person/i, category: 'b-gifts', confidence: 'low', rule: false }
];

type Group = { item: AiItem; txs: Transaction[] };
let pending: { id: string; groups: Group[] } | null = null;

function anonymize(text: string | null): string | null {
  if (!text) return text;
  return text
    .replace(/\b[A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){3,7}(?:\s?[A-Z0-9]{1,3})?\b/g, '[IBAN]')
    .replace(/\b\d{5,}\b/g, '[NR]');
}

const looksLikePerson = (name: string | null) =>
  !!name && /^[A-ZÄÖÜ][a-zäöüß]+ [A-ZÄÖÜ][a-zäöüß]+$/.test(name) && !/gmbh|markt|bäckerei|kino|station/i.test(name);

function prepare(ids: string[]): AiPreview {
  const open = ledgerTxs().filter((t) => !t.categoryId && (!ids.length || ids.includes(t.id)));
  if (!open.length) fail('nothing');
  const groups = new Map<string, Group>();
  let people = 0;
  for (const t of open) {
    const person = settings.hidePeople && looksLikePerson(t.counterparty);
    const key = `${(t.counterparty ?? '').toLowerCase()}|${t.amount > 0 ? 'in' : 'out'}`;
    const g = groups.get(key);
    if (g) {
      g.txs.push(t);
      g.item.count++;
      continue;
    }
    groups.set(key, {
      txs: [t],
      item: {
        item: groups.size + 1,
        counterparty: person ? `[Person ${++people}]` : anonymize(t.counterparty),
        purpose: anonymize(t.purpose),
        bookingText: t.bookingText,
        amount: settings.sendAmounts ? t.amount : null,
        direction: t.amount > 0 ? 'in' : 'out',
        count: 1,
        person
      }
    });
  }
  const list = [...groups.values()];
  pending = { id: `ai-${Date.now()}`, groups: list };
  const items = list.map((g) => g.item);
  const examples = settings.learn
    ? Math.min(40, ledgerTxs().filter((t) => t.categorySource === 'manual').length)
    : 0;
  const lines = items.map((i) =>
    [
      `${i.item}.`,
      i.counterparty ? `counterparty: ${i.counterparty}` : null,
      i.purpose ? `purpose: ${i.purpose}` : null,
      i.amount !== null ? `amount: ${(i.amount / 100).toFixed(2)} EUR` : `direction: ${i.direction}`,
      i.count > 1 ? `count: ${i.count}` : null
    ]
      .filter(Boolean)
      .join(' | ')
  );
  return {
    id: pending.id,
    provider: settings.provider,
    model: settings.models[settings.provider] ?? defaultModels[settings.provider],
    items,
    transactions: open.length,
    remaining: 0,
    examples,
    categories: 52,
    systemPrompt: 'You sort bank transactions of a private household into categories. (Attrappe im Browser)',
    payloads: [`Categories:\nc1 = Food › Groceries\n…\n\nTransactions:\n${lines.join('\n')}`]
  };
}

function suggest(): AiSuggestion[] {
  if (!pending) fail('expired');
  return pending!.groups.map((g) => {
    const text = `${g.item.counterparty} ${g.item.purpose ?? ''}`;
    const guess = guesses.find((x) => x.match.test(text));
    const name = g.txs[0].counterparty ?? '';
    return {
      item: g.item.item,
      ids: g.txs.map((t) => t.id),
      categoryId: guess?.category ?? null,
      confidence: guess?.confidence ?? 'low',
      rule:
        guess?.rule && !g.item.person && name
          ? { field: 'counterparty', operator: 'contains', pattern: name.toLowerCase(), direction: g.item.direction }
          : null
    };
  });
}

export async function aiMock(cmd: string, args: Record<string, any>): Promise<{ handled: boolean; value?: unknown }> {
  const ok = (value?: unknown) => ({ handled: true, value });
  switch (cmd) {
    case 'ai_settings':
      return ok(view());
    case 'ai_settings_save':
      settings = { ...args.settings };
      return ok(view());
    case 'ai_key_save':
      if (args.key) keys[args.provider as AiProvider] = `…${String(args.key).slice(-4)}`;
      else delete keys[args.provider as AiProvider];
      return ok(view());
    case 'ai_probe':
      await wait(400);
      if (args.provider === 'ollama') return ok({ available: true, detail: '0.13.2', models: ['llama3.3', 'qwen3:8b'] });
      if (args.provider === 'claude_code') return ok({ available: true, detail: '2.3.1 (Claude Code)', models: [] });
      return ok({ available: true, detail: null, models: [] });
    case 'ai_test':
      await wait(900);
      if (needsKey(settings.provider) && !keys[settings.provider]) fail('no_key');
      return ok({ provider: settings.provider, model: settings.models[settings.provider] ?? defaultModels[settings.provider], durationMs: 1830, correct: true });
    case 'ai_prepare':
      if (needsKey(settings.provider) && !keys[settings.provider]) fail('no_key');
      return ok(prepare(args.input?.ids ?? []));
    case 'ai_run': {
      await wait(params.get('hold') ? 100_000 : 1600);
      const suggestions = suggest();
      pending = null;
      return ok({ suggestions, failed: 0, requests: 1, error: null, durationMs: 1600 });
    }
    case 'ai_apply': {
      let transactions = 0;
      for (const i of args.input.items as { ids: string[]; categoryId: string }[]) transactions += markAi(i.ids, i.categoryId);
      for (const r of args.input.rules as RuleInput[]) ledgerMock('rule_save', { input: r });
      const byRules = (ledgerMock('rules_apply', {}).value as number) ?? 0;
      return ok({ transactions, rules: args.input.rules.length, byRules });
    }
    default:
      return { handled: false };
  }
}
