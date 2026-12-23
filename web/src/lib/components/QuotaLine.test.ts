import { fireEvent, render, screen, within } from '@testing-library/svelte';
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
  vi.useRealTimers();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

const windows = [
  { label: '5-hour', usedPercent: 42, resetsAt: String(Math.floor(Date.now() / 1000) + 3600) },
  { label: 'Weekly', usedPercent: 91, resetsAt: null }
];

it('shows one compact window and opens every window in a popover', async () => {
  vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const view = render(QuotaLine, { provider: 'pill-provider' });

  expect(await view.findByText('42%')).toBeTruthy();
  expect(view.getByText('5-hour')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: 'Quota windows' }));

  expect(view.getAllByText('5-hour').length).toBe(2);
  expect(view.getByText('Live Quota Windows').closest('.ui-popup')).toBeTruthy();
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
  const view = render(QuotaLine, { provider: 'empty-provider' });
  await Promise.resolve();
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
});

it('renders nothing for non-subscription providers', () => {
  const usage = vi.mocked(api.providerUsage);
  const view = render(QuotaLine, { provider: null });
  expect(usage).not.toHaveBeenCalled();
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
});

it('skips provider usage when plugin.usage is disabled', async () => {
  pluginStore.plugins = [entry(false)];
  const usage = vi.mocked(api.providerUsage);
  const view = render(QuotaLine, { provider: 'disabled-provider' });
  await Promise.resolve();
  expect(usage).not.toHaveBeenCalled();
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
});

it('polls every 60 s and keeps the windows visible while the turn is working', async () => {
  vi.useFakeTimers();
  const usage = vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const view = render(QuotaLine, { provider: 'poll-provider' });
  await vi.advanceTimersByTimeAsync(0);
  expect(usage).toHaveBeenCalledTimes(1);
  expect(view.getByText('42%')).toBeTruthy();

  await view.rerender({ provider: 'poll-provider', working: true });
  expect(view.getByText('42%')).toBeTruthy();
  expect(view.getByText('42%')).toBeTruthy();
  await vi.advanceTimersByTimeAsync(59_999);
  expect(usage).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(usage).toHaveBeenCalledTimes(2);
  expect(view.getByText('42%')).toBeTruthy();
});

it('retains the last known windows across a transient read failure and retries', async () => {
  vi.useFakeTimers();
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const usage = vi.mocked(api.providerUsage);
  usage
    .mockResolvedValueOnce({ windows } as never)
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce({ windows } as never);
  const view = render(QuotaLine, { provider: 'error-provider' });
  await vi.advanceTimersByTimeAsync(0);
  expect(view.getByText('42%')).toBeTruthy();

  await vi.advanceTimersByTimeAsync(60_000);
  expect(usage).toHaveBeenCalledTimes(2);
  expect(view.getByText('42%')).toBeTruthy();
  expect(warn).toHaveBeenCalledWith(
    'Quota refresh for error-provider failed; keeping known windows',
    expect.any(Error)
  );

  await vi.advanceTimersByTimeAsync(60_000);
  expect(usage).toHaveBeenCalledTimes(3);
  expect(view.getByText('42%')).toBeTruthy();
});

it('ignores a quota response that settles after the view is released', async () => {
  vi.useFakeTimers();
  let resolveFirst!: (value: unknown) => void;
  const usage = vi.mocked(api.providerUsage)
    .mockReturnValueOnce(new Promise((resolve) => { resolveFirst = resolve; }) as never)
    .mockReturnValueOnce(new Promise(() => {}) as never);
  const view = render(QuotaLine, { provider: 'late-provider' });
  await vi.advanceTimersByTimeAsync(0);
  view.unmount();
  resolveFirst({ windows });
  await vi.advanceTimersByTimeAsync(0);
  const second = render(QuotaLine, { provider: 'late-provider' });
  await vi.advanceTimersByTimeAsync(0);
  expect(within(second.container).queryByText('42%')).toBeNull();
  expect(usage).toHaveBeenCalledTimes(2);
});

it('releases polling and hides the line when plugin.usage is disabled after render', async () => {
  vi.useFakeTimers();
  const usage = vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const view = render(QuotaLine, { provider: 'disabled-after' });
  await vi.advanceTimersByTimeAsync(0);
  expect(view.getByText('42%')).toBeTruthy();

  pluginStore.plugins = [entry(false)];
  await vi.advanceTimersByTimeAsync(0);
  expect(view.queryByRole('button', { name: 'Quota windows' })).toBeNull();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(usage).toHaveBeenCalledTimes(1);
});
it('shares one fetch and one 60 s poller across two mounted views', async () => {
  vi.useFakeTimers();
  const usage = vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const pill = render(QuotaLine, { provider: 'shared-provider' });
  const row = render(QuotaLine, { provider: 'shared-provider', variant: 'row' });
  await vi.advanceTimersByTimeAsync(0);
  expect(within(pill.container).getByText('42%')).toBeTruthy();
  expect(within(row.container).getByText('42%')).toBeTruthy();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(usage).toHaveBeenCalledTimes(2);
  pill.unmount();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(usage).toHaveBeenCalledTimes(3);
  row.unmount();
  await vi.advanceTimersByTimeAsync(120_000);
  expect(usage).toHaveBeenCalledTimes(3);
});

it('row variant shows the primary window and toggles every window with reset times on tap', async () => {
  vi.mocked(api.providerUsage).mockResolvedValue({ windows } as never);
  const view = render(QuotaLine, { provider: 'row-provider', variant: 'row' });
  const button = await view.findByRole('button', { name: 'Quota windows' });
  expect(button.getAttribute('aria-expanded')).toBe('false');
  expect(button.textContent).toContain('5-hour');
  expect(button.textContent).toContain('42%');
  expect(view.queryByText('Weekly')).toBeNull();

  await fireEvent.click(button);
  expect(button.getAttribute('aria-expanded')).toBe('true');
  expect(view.getByText('Weekly')).toBeTruthy();
  expect(view.getByText('91% used')).toBeTruthy();
  expect(view.getAllByText(/^Resets /)).toHaveLength(2);
  expect(view.getByRole('meter', { name: 'Weekly' }).getAttribute('aria-valuenow')).toBe('91');

  await fireEvent.click(button);
  expect(button.getAttribute('aria-expanded')).toBe('false');
  expect(view.queryByText('Weekly')).toBeNull();
});
