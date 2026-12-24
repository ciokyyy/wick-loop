import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import Usage from './Usage.svelte';

it('shows real windows and balances and refreshes without changing credentials', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'openai-codex', name: 'ChatGPT', signedIn: true, auth: 'login', accounts: [] },
    { id: 'openrouter', name: 'OpenRouter', signedIn: true, auth: 'key', accounts: [] }
  ]);
  const usage = vi.spyOn(api, 'providerUsage').mockImplementation(async (id) => id === 'openrouter'
    ? { windows: [], balance: { currency: 'USD', remaining: 12.34 }, error: null }
    : { windows: [{ label: '5-hour', usedPercent: 42, resetsAt: null }], balance: null, error: null });
  render(Usage);
  expect(await screen.findByText('42% used')).toBeTruthy();
  expect(screen.getByText('USD 12.34 remaining')).toBeTruthy();
  expect(screen.getAllByText('No reset time reported')).toHaveLength(1);
  await fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
  await waitFor(() => expect(usage).toHaveBeenCalledWith('openrouter', true));
  vi.restoreAllMocks();
});

it('flags a signed-in provider whose usage cannot be read instead of calling it Ready', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'claude', name: 'Claude', signedIn: true, auth: 'login', accounts: [] }
  ]);
  vi.spyOn(api, 'providerUsage').mockResolvedValue({
    windows: [], balance: null, error: 'Provider credentials expired. Reconnect in Providers.'
  });
  render(Usage);
  expect(await screen.findByText('Needs attention')).toBeTruthy();
  expect(screen.queryByText('Ready')).toBeNull();
  vi.restoreAllMocks();
});

it('links a signed-out provider to the Providers page', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'claude', name: 'Claude', signedIn: false, auth: 'login', accounts: [] }
  ]);
  render(Usage);
  const link = await screen.findByRole('link', { name: 'Connect it on Providers' });
  expect(link.getAttribute('href')).toBe('/providers');
  expect(screen.getByText('Off')).toBeTruthy();
  vi.restoreAllMocks();
});

it('shows a matched skeleton until provider usage is ready, without empty provider cards', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'claude', name: 'Claude', signedIn: true, auth: 'login', accounts: [] }
  ]);
  let resolveUsage!: (value: Awaited<ReturnType<typeof api.providerUsage>>) => void;
  const usage = vi.spyOn(api, 'providerUsage').mockReturnValue(new Promise((resolve) => { resolveUsage = resolve; }));
  render(Usage);
  expect(screen.getByRole('status', { name: 'Loading usage' })).toBeTruthy();
  expect(screen.queryByText('Reading usage…')).toBeNull();
  await waitFor(() => expect(usage).toHaveBeenCalled());
  expect(screen.queryByText('Reading usage…')).toBeNull();
  expect(screen.queryByText('Claude')).toBeNull();
  resolveUsage({ windows: [{ label: '5-hour', usedPercent: 42, resetsAt: null }], balance: null, error: null });
  expect(await screen.findByText('42% used')).toBeTruthy();
  expect(screen.getAllByText('Claude').length).toBeGreaterThan(0);
  expect(screen.queryByRole('status', { name: 'Loading usage' })).toBeNull();
  vi.restoreAllMocks();
});

it('shows an explained empty state with a retry action when the daemon reports no providers', async () => {
  const listProviders = vi.spyOn(api, 'listProviders').mockResolvedValue([]);
  render(Usage);
  expect(await screen.findByText('No usage providers')).toBeTruthy();
  expect(screen.getByText('No providers reported by the daemon. Connect one on Providers to see usage.')).toBeTruthy();
  expect(document.querySelector('[data-empty-state] svg')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Check again' }));
  await waitFor(() => expect(listProviders).toHaveBeenCalledTimes(2));
  vi.restoreAllMocks();
});

it('keeps the Refresh label on the initial skeleton and fades provider cards in', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'claude', name: 'Claude', signedIn: true, auth: 'login', accounts: [] }
  ]);
  let resolveUsage!: (value: Awaited<ReturnType<typeof api.providerUsage>>) => void;
  vi.spyOn(api, 'providerUsage').mockReturnValue(new Promise((resolve) => { resolveUsage = resolve; }));
  const view = render(Usage);
  expect(screen.getByRole('status', { name: 'Loading usage' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Refresh' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Refresh' }).parentElement?.className).toContain('py-2');
  expect(screen.queryByRole('button', { name: 'Refreshing…' })).toBeNull();
  resolveUsage({ windows: [{ label: '5-hour', usedPercent: 42, resetsAt: null }], balance: null, error: null });
  expect(await screen.findByText('42% used')).toBeTruthy();
  expect(view.container.querySelector('.fade-in')).toBeTruthy();
  vi.restoreAllMocks();
});
