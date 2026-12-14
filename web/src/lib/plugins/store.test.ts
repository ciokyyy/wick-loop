import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';

vi.mock('$lib/api', () => ({
  api: {
    listPlugins: vi.fn(),
    updatePlugin: vi.fn(),
    reloadPlugin: vi.fn(),
    getPluginLogs: vi.fn(),
    addExternalPlugin: vi.fn(),
    removeExternalPlugin: vi.fn()
  }
}));

const listPlugins = vi.mocked(api.listPlugins);
const updatePlugin = vi.mocked(api.updatePlugin);
const reloadPlugin = vi.mocked(api.reloadPlugin);
const getPluginLogs = vi.mocked(api.getPluginLogs);
const addExternalPlugin = vi.mocked(api.addExternalPlugin);
const removeExternalPlugin = vi.mocked(api.removeExternalPlugin);

const entry = (id: string, patch: Partial<PluginStatusDto> = {}): PluginStatusDto => ({
  id,
  kind: 'builtin',
  enabled: true,
  devMode: false,
  active: true,
  state: 'running',
  generation: 0,
  error: null,
  manifest: null,
  ...patch
});

async function fresh() {
  vi.resetModules();
  return import('./store.svelte');
}

beforeEach(() => {
  vi.clearAllMocks();
  listPlugins.mockResolvedValue([]);
  updatePlugin.mockResolvedValue(entry('plugin.design'));
  reloadPlugin.mockResolvedValue(entry('plugin.design'));
  getPluginLogs.mockResolvedValue({ lines: ['started'] });
  addExternalPlugin.mockResolvedValue(entry('demo', { kind: 'external' }));
  removeExternalPlugin.mockResolvedValue(undefined as never);
});

describe('plugin store', () => {
  it('loads plugins, tracks generation and defaults unloaded plugins to enabled', async () => {
    const { pluginStore, refreshPlugins } = await fresh();
    expect(pluginStore.isEnabled('plugin.design')).toBe(true);
    listPlugins.mockResolvedValue([
      entry('plugin.design', { generation: 2, enabled: true }),
      entry('harness.pi', { generation: 5, enabled: false })
    ]);
    await refreshPlugins();
    expect(pluginStore.plugins).toHaveLength(2);
    expect(pluginStore.generation).toBe(5);
    expect(pluginStore.loading).toBe(false);
    expect(pluginStore.error).toBeNull();
    expect(pluginStore.isEnabled('plugin.design')).toBe(true);
    expect(pluginStore.isEnabled('harness.pi')).toBe(false);
    expect(pluginStore.isEnabled('missing')).toBe(false);
  });

  it('toggles enabled and dev mode through updatePlugin and refreshes', async () => {
    const { pluginStore, togglePlugin, setDevMode } = await fresh();
    await togglePlugin('plugin.design', false);
    expect(updatePlugin).toHaveBeenCalledWith('plugin.design', { enabled: false });
    expect(listPlugins).toHaveBeenCalledTimes(1);
    await setDevMode('demo', true);
    expect(updatePlugin).toHaveBeenCalledWith('demo', { devMode: true });
    expect(listPlugins).toHaveBeenCalledTimes(2);
    expect(pluginStore.plugins).toEqual([]);
  });

  it('reloads, adds and removes external plugins, and fetches logs', async () => {
    const { reloadPlugin: reload, addExternal, removeExternal, fetchLogs } = await fresh();
    await reload('plugin.design');
    expect(reloadPlugin).toHaveBeenCalledWith('plugin.design');
    await addExternal('/tmp/demo');
    expect(addExternalPlugin).toHaveBeenCalledWith('/tmp/demo');
    await removeExternal('demo');
    expect(removeExternalPlugin).toHaveBeenCalledWith('demo');
    expect(listPlugins).toHaveBeenCalledTimes(3);
    await expect(fetchLogs('plugin.design')).resolves.toEqual({ lines: ['started'] });
    expect(getPluginLogs).toHaveBeenCalledWith('plugin.design');
  });

  it('updates generation from plugins_changed and refetches', async () => {
    const { pluginStore, handlePluginsChanged } = await fresh();
    await handlePluginsChanged({ pluginId: 'demo', generation: 9 });
    expect(pluginStore.generation).toBe(9);
    expect(listPlugins).toHaveBeenCalledTimes(1);
    await handlePluginsChanged({ pluginId: 'demo' });
    expect(listPlugins).toHaveBeenCalledTimes(2);
  });

  it('surfaces refresh errors without throwing', async () => {
    const { pluginStore, refreshPlugins } = await fresh();
    listPlugins.mockRejectedValue(new Error('daemon down'));
    await refreshPlugins();
    expect(pluginStore.error).toBe('daemon down');
    expect(pluginStore.loading).toBe(false);
  });
  it('ignores stale refresh responses', async () => {
    const { pluginStore, refreshPlugins } = await fresh();
    let resolveFirst!: (value: PluginStatusDto[]) => void;
    let resolveSecond!: (value: PluginStatusDto[]) => void;
    listPlugins
      .mockReturnValueOnce(new Promise<PluginStatusDto[]>((resolve) => { resolveFirst = resolve; }))
      .mockReturnValueOnce(new Promise<PluginStatusDto[]>((resolve) => { resolveSecond = resolve; }));
    const first = refreshPlugins();
    const second = refreshPlugins();
    resolveSecond([entry('newer', { generation: 8 })]);
    await second;
    resolveFirst([entry('older', { generation: 1 })]);
    await first;
    expect(pluginStore.plugins.map((plugin) => plugin.id)).toEqual(['newer']);
    expect(pluginStore.generation).toBe(8);
    expect(pluginStore.loading).toBe(false);
  });
});
