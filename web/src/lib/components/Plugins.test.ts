import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import Plugins from './Plugins.svelte';
import { pluginStore } from '$lib/plugins/store.svelte';

const builtin = {
  id: 'plugin.craft',
  kind: 'builtin',
  enabled: true,
  devMode: false,
  active: true,
  state: 'running',
  generation: 1,
  error: null,
  manifest: null
};

const appExternal = {
  id: 'notes',
  kind: 'external',
  enabled: true,
  devMode: false,
  active: true,
  state: 'running',
  generation: 3,
  error: null,
  appProjectId: 'app-notes',
  manifest: { title: 'Demo App', version: '0.1.0', hasServer: true, hasDevUrl: false, hasMcp: false, ui: {}, app: { title: 'Demo App', entry: 'index.html', layout: 'default' } }
};

const external = {
  id: 'demo',
  kind: 'external',
  enabled: true,
  devMode: false,
  active: true,
  state: 'running',
  generation: 2,
  error: null,
  manifest: { title: 'Demo Plugin', version: '0.1.0', hasServer: true, hasDevUrl: true, hasMcp: false, ui: {} }
};

async function mount(plugins = [builtin, external]) {
  pluginStore.plugins = [];
  pluginStore.loaded = false;
  pluginStore.loading = false;
  pluginStore.error = null;
  pluginStore.generation = 0;
  const list = vi.spyOn(api, 'listPlugins').mockResolvedValue(plugins as never);
  vi.spyOn(api, 'updatePlugin').mockImplementation(async (id: string, patch: { enabled?: boolean | null; devMode?: boolean | null } | undefined) => {
    const base = plugins.find((p) => p.id === id) ?? builtin;
    return { ...base, ...(patch?.enabled != null ? { enabled: patch.enabled } : {}), ...(patch?.devMode != null ? { devMode: patch.devMode } : {}) } as never;
  });
  render(Plugins);
  await screen.findByText('Demo Plugin');
  return list;
}

afterEach(() => {
  vi.restoreAllMocks();
});

it('renders built-in and external plugin cards with status badges', async () => {
  await mount();
  expect(screen.getByText('Built-in Plugins')).toBeTruthy();
  expect(screen.queryByRole('region', { name: 'Built-in plugins' })).toBeNull();
  expect(screen.queryByRole('region', { name: 'External plugins' })).toBeNull();
  expect(screen.getByText('External Plugins')).toBeTruthy();
  expect(screen.getByText('Craft apps')).toBeTruthy();
  expect(screen.getByText('plugin.craft')).toBeTruthy();
  expect(screen.getByText('demo')).toBeTruthy();
  expect(screen.getAllByText('running').length).toBe(2);
  expect(screen.getByRole('switch', { name: 'Enable Demo Plugin' })).toBeTruthy();
  expect(screen.getByRole('switch', { name: 'Developer mode for Demo Plugin' })).toBeTruthy();
});

it('toggles enable and dev mode switches through updatePlugin', async () => {
  const list = await mount();
  const update = vi.mocked(api.updatePlugin);
  await fireEvent.click(screen.getByRole('switch', { name: 'Enable Demo Plugin' }));
  await waitFor(() => expect(update).toHaveBeenCalledWith('demo', { enabled: false }));
  await waitFor(() => expect(list).toHaveBeenCalledTimes(2));
  await fireEvent.click(screen.getByRole('switch', { name: 'Developer mode for Demo Plugin' }));
  await waitFor(() => expect(update).toHaveBeenCalledWith('demo', { devMode: true }));
});

it('opens the logs disclosure and reloads and removes externals', async () => {
  await mount();
  const logs = vi.spyOn(api, 'getPluginLogs').mockResolvedValue({ lines: ['booted', 'ready'] });
  const reload = vi.spyOn(api, 'reloadPlugin').mockResolvedValue(external as never);
  const remove = vi.spyOn(api, 'removeExternalPlugin').mockResolvedValue(undefined as never);
  await fireEvent.click(screen.getByRole('button', { name: 'Logs for Demo Plugin' }));
  const logText = await screen.findByText(/booted/);
  expect(logText).toBeTruthy();
  expect(logText.className).not.toContain('max-h-');
  expect(logText.className).not.toContain('overflow-auto');
  expect(logs).toHaveBeenCalledWith('demo');
  await fireEvent.click(screen.getByRole('button', { name: 'Reload Demo Plugin' }));
  await waitFor(() => expect(reload).toHaveBeenCalledWith('demo'));
  await fireEvent.click(screen.getByRole('button', { name: 'Remove Demo Plugin' }));
  await waitFor(() => expect(remove).toHaveBeenCalledWith('demo'));
});

it('confirms before removing an App plugin', async () => {
  await mount([builtin, external, appExternal]);
  const remove = vi.spyOn(api, 'removeExternalPlugin').mockResolvedValue(undefined as never);
  await fireEvent.click(screen.getByRole('button', { name: 'Remove Demo App' }));
  const dialog = await screen.findByRole('alertdialog');
  expect(within(dialog).getByText('Remove Demo App?')).toBeTruthy();
  expect(
    within(dialog).getByText('Archives its App Sessions and keeps <data_root>/apps/notes/ on disk.')
  ).toBeTruthy();
  expect(remove).not.toHaveBeenCalled();
  await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
  expect(remove).not.toHaveBeenCalled();
  await fireEvent.click(screen.getByRole('button', { name: 'Remove Demo App' }));
  const again = await screen.findByRole('alertdialog');
  await fireEvent.click(within(again).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(remove).toHaveBeenCalledWith('notes', true));
});

it('submits an external plugin path and renders inline API errors', async () => {
  await mount();
  const add = vi.spyOn(api, 'addExternalPlugin').mockResolvedValueOnce({ ...external, id: 'extra' } as never);
  const input = screen.getByLabelText('External plugin path');
  await fireEvent.input(input, { target: { value: '/tmp/extra' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Add plugin' }));
  await waitFor(() => expect(add).toHaveBeenCalledWith('/tmp/extra'));
  add.mockRejectedValueOnce(new Error('path is not a plugin'));
  await fireEvent.input(input, { target: { value: '/tmp/bad' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Add plugin' }));
  expect(await screen.findByText('path is not a plugin')).toBeTruthy();
});

it('validates an empty path and toggles log states', async () => {
  await mount();
  const add = vi.spyOn(api, 'addExternalPlugin');
  await fireEvent.click(screen.getByRole('button', { name: 'Add plugin' }));
  expect(screen.getByText('Enter a plugin directory path.')).toBeTruthy();
  expect(add).not.toHaveBeenCalled();
  const logs = vi.spyOn(api, 'getPluginLogs').mockRejectedValueOnce(new Error('logs unavailable'));
  const logsButton = screen.getByRole('button', { name: 'Logs for Demo Plugin' });
  await fireEvent.click(logsButton);
  expect(await screen.findByText('logs unavailable')).toBeTruthy();
  await fireEvent.click(logsButton);
  expect(screen.queryByText('logs unavailable')).toBeNull();
  logs.mockResolvedValueOnce({ lines: [] });
  await fireEvent.click(logsButton);
  expect(await screen.findByText('No log lines.')).toBeTruthy();
  await fireEvent.click(logsButton);
  expect(screen.queryByText('No log lines.')).toBeNull();
});

it('rolls back a failed switch and surfaces operation errors', async () => {
  await mount();
  const update = vi.mocked(api.updatePlugin);
  let rejectUpdate!: (cause: Error) => void;
  update.mockImplementationOnce(() => new Promise<never>((_, reject) => { rejectUpdate = reject; }));
  const enable = screen.getByRole('switch', { name: 'Enable Demo Plugin' }) as HTMLButtonElement;
  await fireEvent.click(enable);
  await waitFor(() => expect(enable.disabled).toBe(true));
  rejectUpdate(new Error('toggle failed'));
  expect(await screen.findByText('toggle failed')).toBeTruthy();
  const reset = screen.getByRole('switch', { name: 'Enable Demo Plugin' }) as HTMLButtonElement;
  await waitFor(() => expect(reset.disabled).toBe(false));
  expect(reset.getAttribute('aria-checked')).toBe('true');
  vi.spyOn(api, 'reloadPlugin').mockRejectedValueOnce(new Error('reload failed'));
  await fireEvent.click(screen.getByRole('button', { name: 'Reload Demo Plugin' }));
  expect(await screen.findByText('reload failed')).toBeTruthy();
  vi.spyOn(api, 'removeExternalPlugin').mockRejectedValueOnce(new Error('remove failed'));
  await fireEvent.click(screen.getByRole('button', { name: 'Remove Demo Plugin' }));
  expect(await screen.findByText('remove failed')).toBeTruthy();
});

it('shows titles and descriptions for the built-in view, workspace and service plugins', async () => {
  const views = ['plugin.usage', 'plugin.status', 'plugin.cache', 'plugin.spec'].map((id) => ({ ...builtin, id }));
  const workspace = ['plugin.skills', 'plugin.craft', 'plugin.prompts', 'plugin.personas'].map((id) => ({ ...builtin, id }));
  const service = ['plugin.transcribe', 'plugin.push', 'plugin.titles', 'plugin.supervision'].map((id) => ({ ...builtin, id }));
  await mount([...views, ...workspace, ...service, external]);
  expect(screen.getByText('Usage')).toBeTruthy();
  expect(screen.getByText('Provider usage and cost dashboards.')).toBeTruthy();
  expect(screen.getByText('Status')).toBeTruthy();
  expect(screen.getByText('Prompt cache')).toBeTruthy();
  expect(screen.getByText('Spec')).toBeTruthy();
  expect(screen.getByText('Skills')).toBeTruthy();
  expect(screen.getByText('Workspace skills browser and management.')).toBeTruthy();
  expect(screen.getByText('Craft apps')).toBeTruthy();
  expect(screen.getByText('Craft apps, FigCraft design canvas and plugin Skills.')).toBeTruthy();
  expect(screen.getByText('Prompt templates')).toBeTruthy();
  expect(screen.getByText('Prompt template editor in Settings.')).toBeTruthy();
  expect(screen.getByText('Personas')).toBeTruthy();
  expect(screen.getByText('Goldfish subagent personas.')).toBeTruthy();
  expect(screen.getByText('Voice input')).toBeTruthy();
  expect(screen.getByText('Speech-to-text dictation in the Composer and Issue title or description.')).toBeTruthy();
  expect(screen.getByText('Push notifications')).toBeTruthy();
  expect(screen.getByText('Browser notifications for milestones, errors and questions.')).toBeTruthy();
  expect(screen.getByText('Session titles')).toBeTruthy();
  expect(screen.getByText('Automatic AI-generated Session titles.')).toBeTruthy();
  expect(screen.getByText('Subagent supervision')).toBeTruthy();
  expect(screen.getByText('Spawn, steer, stop and collect Subagent Sessions.')).toBeTruthy();
});
