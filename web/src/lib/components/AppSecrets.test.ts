import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import AppSecrets from './AppSecrets.svelte';

vi.mock('$lib/api', () => ({
  api: {
    getPluginSecrets: vi.fn(),
    putPluginSecrets: vi.fn(),
    listPlugins: vi.fn()
  }
}));

const project = { id: 'app-notes', name: 'Notes', root: '/apps/notes', tools: [], kind: 'app' as const, appPluginId: 'notes' };
const plugin = (restartPending = false): PluginStatusDto => ({
  id: 'notes', kind: 'external', enabled: true, devMode: false, active: true,
  state: 'running', generation: 1, error: null, manifest: null, appProjectId: 'app-notes',
  restartPending
});

beforeEach(() => {
  pluginStore.plugins = [plugin()];
  pluginStore.loaded = true;
  vi.mocked(api.listPlugins).mockResolvedValue([plugin()]);
  vi.mocked(api.getPluginSecrets).mockResolvedValue({ names: ['API_KEY'] });
  vi.mocked(api.putPluginSecrets).mockResolvedValue({ names: ['API_KEY'] });
});

afterEach(() => {
  pluginStore.plugins = [];
});

it('lists server secret names only and explains the Session env boundary', async () => {
  render(AppSecrets, { project });
  expect(await screen.findByText('API_KEY')).toBeTruthy();
  expect(api.getPluginSecrets).toHaveBeenCalledWith('notes');
  expect(screen.getByRole('heading', { name: 'Server secrets' })).toBeTruthy();
  expect(screen.getByText(/Session env stays under Project Env/)).toBeTruthy();
  expect(screen.getByText('••••••••••')).toBeTruthy();
});

it('adds a write-only secret and refreshes plugin status', async () => {
  vi.mocked(api.getPluginSecrets).mockResolvedValue({ names: [] });
  vi.mocked(api.putPluginSecrets).mockResolvedValue({ names: ['NEW_TOKEN'] });
  render(AppSecrets, { project });
  expect(await screen.findByText('No secrets yet.')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Add secret' }));
  await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'NEW_TOKEN' } });
  await fireEvent.input(screen.getByLabelText('Value'), { target: { value: 'v' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Save secret' }));
  expect(api.putPluginSecrets).toHaveBeenCalledWith('notes', { NEW_TOKEN: 'v' });
  expect(await screen.findByText('NEW_TOKEN')).toBeTruthy();
  await vi.waitFor(() => expect(api.listPlugins).toHaveBeenCalled());
});

it('replaces a secret without showing the stored value again', async () => {
  vi.mocked(api.putPluginSecrets).mockResolvedValue({ names: ['API_KEY'] });
  render(AppSecrets, { project });
  await fireEvent.click(await screen.findByRole('button', { name: 'Edit API_KEY' }));
  const name = screen.getByLabelText('Name') as HTMLInputElement;
  expect(name.value).toBe('API_KEY');
  expect(name.disabled).toBe(true);
  await fireEvent.input(screen.getByLabelText('Value'), { target: { value: 'second' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Save secret' }));
  expect(api.putPluginSecrets).toHaveBeenCalledWith('notes', { API_KEY: 'second' });
  await fireEvent.click(screen.getByRole('button', { name: 'Edit API_KEY' }));
  expect((screen.getByLabelText('Value') as HTMLInputElement).value).toBe('');
});

it('removes a secret', async () => {
  vi.mocked(api.putPluginSecrets).mockResolvedValue({ names: [] });
  render(AppSecrets, { project });
  await fireEvent.click(await screen.findByRole('button', { name: 'Remove API_KEY' }));
  expect(api.putPluginSecrets).toHaveBeenCalledWith('notes', {}, ['API_KEY']);
  expect(await screen.findByText('No secrets yet.')).toBeTruthy();
});

it('shows the restartPending banner from plugin status', async () => {
  pluginStore.plugins = [plugin(true)];
  render(AppSecrets, { project });
  expect(await screen.findByRole('status')).toBeTruthy();
  expect(screen.getByText(/Restart pending/)).toBeTruthy();
});

it('keeps the dialog open when saving fails and shows load failures', async () => {
  vi.mocked(api.getPluginSecrets).mockResolvedValueOnce({ names: [] });
  vi.mocked(api.putPluginSecrets).mockRejectedValueOnce(new Error('400 invalid secret name'));
  render(AppSecrets, { project });
  await fireEvent.click(await screen.findByRole('button', { name: 'Add secret' }));
  await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'BAD-NAME' } });
  await fireEvent.input(screen.getByLabelText('Value'), { target: { value: 'v' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Save secret' }));
  expect(await screen.findByText('400 invalid secret name')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Save secret' })).toBeTruthy();
});
