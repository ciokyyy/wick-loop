import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import QuotaLine from './QuotaLine.svelte';

vi.mock('$lib/api', () => ({ api: { providerUsage: vi.fn() } }));

const entry = (enabled: boolean): PluginStatusDto => ({
  id: 'plugin.usage', kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry(true)];
  vi.mocked(api.providerUsage).mockReset();
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

const windows = [
  { label: '5-hour', usedPercent: 42, resetsAt: String(Math.floor(Date.now() / 1000) + 3600) },
  { label: 'Weekly', usedPercent: 91, resetsAt: null }
];

it('shows one compact window and opens every window in a popover', async () => {
  vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const view = render(QuotaLine, { provider: 'anthropic' });

  expect(await view.findByText('42%')).toBeTruthy();
  expect(view.getByText('5-hour')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: 'Quota windows' }));

  expect(view.getAllByText('5-hour').length).toBe(2);
  expect(view.getByText('91% used')).toBeTruthy();
  expect(view.getByRole('meter', { name: 'Weekly' }).getAttribute('aria-valuenow')).toBe('91');
  expect(
    view.getByRole('meter', { name: 'Weekly' }).querySelector('[data-slot="meter-indicator"]')?.className
  ).toContain('bg-status-failed');
  expect(
    view.getByRole('meter', { name: '5-hour' }).querySelector('[data-slot="meter-indicator"]')?.className
  ).toContain('bg-status-done');
});

it('stays out of the way when the provider has no windows', async () => {
  vi.mocked(api.providerUsage).mockResolvedValue({ windows: [] } as never);
  const view = render(QuotaLine, { provider: 'anthropic' });
  await Promise.resolve();
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
});

it('skips provider usage when plugin.usage is disabled', async () => {
  pluginStore.plugins = [entry(false)];
  const usage = vi.mocked(api.providerUsage);
  const view = render(QuotaLine, { provider: 'anthropic' });
  await Promise.resolve();
  expect(usage).not.toHaveBeenCalled();
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
});
