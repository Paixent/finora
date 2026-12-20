// Verbindung zwischen der Plugin-Ansicht und ihren Bausteinen.
import { getContext, setContext } from 'svelte';

export interface PluginContext {
  /** Schickt eine Aktion an das Plugin. */
  act(action: string, payload?: unknown, values?: Record<string, unknown>): Promise<void>;
  /** Wechselt zu einer Seite des Plugins (`page:<id>`). */
  navigate(target: string): void;
  /** Rückfrage vor gefährlichen Aktionen. */
  confirm(text: string): Promise<boolean>;
  busy(): boolean;
  /** Widget auf der Übersicht (kleiner, ohne Dialoge über der ganzen Seite) */
  compact: boolean;
}

const KEY = Symbol('plugin');

export function setPluginContext(ctx: PluginContext) {
  setContext(KEY, ctx);
}

export function pluginContext(): PluginContext {
  return getContext<PluginContext>(KEY);
}

/** Werte aus dem JSON des Plugins sicher lesen. */
export const str = (v: unknown): string | null => (typeof v === 'string' ? v : null);
export const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
export const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
export const rec = (v: unknown): Record<string, unknown> =>
  v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {};

const TONES = ['ok', 'warn', 'danger', 'muted', 'accent', 'info'];
export const tone = (v: unknown): string | null => (typeof v === 'string' && TONES.includes(v) ? v : null);
