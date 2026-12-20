// Zustand der Erweiterungen: installierte Themes und Sprachen (schon vor dem Entsperren)
// und Plugins (erst nach dem Entsperren, sie stehen in der verschlüsselten Datenbank).
import { api } from './api';
import { i18n, registerLocales } from './i18n/index.svelte';
import { categoryName, ledger } from './ledger.svelte';
import { setCatalog, textOf } from './themes.svelte';
import type { LocalText, PluginCall, PluginInfo, PluginReply } from './types';

export const extensions = $state({
  plugins: [] as PluginInfo[],
  pluginsLoaded: false
});

/** Themes und Sprachen aus dem Datenordner laden. Fehler sind hier nicht schlimm: dann gelten die mitgelieferten. */
export async function loadThemesAndLocales() {
  const [themes, locales] = await Promise.allSettled([api.themes(), api.locales()]);
  if (themes.status === 'fulfilled') setCatalog(themes.value);
  if (locales.status === 'fulfilled') registerLocales(locales.value);
}

export async function loadPlugins() {
  extensions.plugins = await api.plugins();
  extensions.pluginsLoaded = true;
}

/** Plugin in der Liste ersetzen (nach Ein-/Ausschalten). */
export function updatePlugin(p: PluginInfo) {
  const i = extensions.plugins.findIndex((x) => x.id === p.id);
  if (i >= 0) extensions.plugins[i] = p;
  else extensions.plugins.push(p);
}

export function activePlugins(): PluginInfo[] {
  return extensions.plugins.filter((p) => p.enabled);
}

export function local(text: LocalText | null | undefined): string {
  return textOf(text ?? undefined, i18n.locale);
}

/** Ruft ein Plugin auf; Kategorienamen gehen nur an Plugins, die Kategorien sehen dürfen. */
export function callPlugin(plugin: PluginInfo, input: Omit<PluginCall, 'id' | 'locale' | 'categoryNames'>): Promise<PluginReply> {
  const needsNames = plugin.granted.some((g) => g === 'categories' || g === 'reports' || g === 'budgets');
  const categoryNames: Record<string, string> = {};
  if (needsNames) for (const c of ledger.categories) categoryNames[c.id] = categoryName(c);
  return api.pluginCall({ ...input, id: plugin.id, locale: i18n.locale, categoryNames });
}

/** Adresse einer Plugin-Seite in der App. */
export function pluginHref(id: string, page: string): string {
  return `/plugin?id=${encodeURIComponent(id)}&page=${encodeURIComponent(page)}`;
}
