import { api } from '$lib/api';
import type { PluginLogsDto, PluginStatusDto } from '$lib/api/types';

export const pluginStore = $state({
  plugins: [] as PluginStatusDto[],
  loading: false,
  error: null as string | null,
  generation: 0,
  loaded: false,
  isEnabled(id: string): boolean {
    if (!pluginStore.loaded) return true;
    return pluginStore.plugins.find((plugin) => plugin.id === id)?.enabled === true;
  }
});

let refreshSeq = 0;

export async function refreshPlugins() {
  const seq = ++refreshSeq;
  pluginStore.loading = true;
  try {
    const list = await api.listPlugins();
    if (seq !== refreshSeq) return;
    pluginStore.plugins = list;
    pluginStore.loaded = true;
    const max = list.reduce((value, plugin) => Math.max(value, plugin.generation ?? 0), 0);
    pluginStore.generation = Math.max(pluginStore.generation, max);
    pluginStore.error = null;
  } catch (cause) {
    if (seq !== refreshSeq) return;
    pluginStore.error = cause instanceof Error ? cause.message : String(cause);
  } finally {
    if (seq === refreshSeq) pluginStore.loading = false;
  }
}

export async function togglePlugin(id: string, enabled: boolean) {
  await api.updatePlugin(id, { enabled });
  await refreshPlugins();
}

export async function setDevMode(id: string, devMode: boolean) {
  await api.updatePlugin(id, { devMode });
  await refreshPlugins();
}

export async function reloadPlugin(id: string) {
  await api.reloadPlugin(id);
  await refreshPlugins();
}

export async function addExternal(path: string) {
  await api.addExternalPlugin(path);
  await refreshPlugins();
}

export async function removeExternal(id: string, confirm = false) {
  if (confirm) await api.removeExternalPlugin(id, true);
  else await api.removeExternalPlugin(id);
  await refreshPlugins();
}
export function fetchLogs(id: string): Promise<PluginLogsDto> {
  return api.getPluginLogs(id);
}

export async function handlePluginsChanged(payload: { pluginId?: string; generation?: number }) {
  if (typeof payload.generation === 'number') {
    pluginStore.generation = Math.max(pluginStore.generation, payload.generation);
  }
  await refreshPlugins();
}
