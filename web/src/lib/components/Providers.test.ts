import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import Providers from './Providers.svelte';

afterEach(() => vi.restoreAllMocks());

it('shows the CLI saying the pasted code was rejected', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'claude', name: 'Claude', signedIn: false, auth: 'login', accounts: [] }
  ]);
  vi.spyOn(api, 'startClaudeLogin').mockResolvedValue({
    id: 'c1',
    state: 'running',
    url: 'https://claude.ai/oauth/authorize?abc',
    output: 'Paste code here if prompted\r\n> \r\n\u2718 That doesn\'t look like the full code.\r\n'
  });
  render(Providers, { onmodels: () => {} });
  await fireEvent.click(await screen.findByRole('button', { name: 'Connect' }));
  expect(await screen.findByText(/doesn't look like the full code/)).toBeTruthy();
});

it('renders a login flow inside its provider card instead of a new card', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'openai-codex', name: 'ChatGPT', signedIn: false, auth: 'login', accounts: [] }
  ]);
  vi.spyOn(api, 'startCodexLogin').mockResolvedValue({
    id: 'l1',
    state: 'running',
    userCode: 'ABCD-1234',
    verificationUri: 'https://auth.example/device'
  });
  render(Providers, { onmodels: () => {} });
  await fireEvent.click(await screen.findByRole('button', { name: 'Connect' }));
  expect(await screen.findByText('ABCD-1234')).toBeTruthy();
  expect(screen.getByText('Waiting for sign-in')).toBeTruthy();
  expect(screen.getAllByText('ChatGPT')).toHaveLength(1);
  expect(screen.queryByRole('button', { name: 'Connect' })).toBeNull();
});

it('refreshes the model list from its button', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([]);
  const refresh = vi.spyOn(api, 'refreshModels').mockResolvedValue([]);
  const onmodels = vi.fn();
  render(Providers, { onmodels });
  await fireEvent.click(await screen.findByRole('button', { name: 'Refresh models' }));
  await vi.waitFor(() => expect(onmodels).toHaveBeenCalledWith([]));
  expect(refresh).toHaveBeenCalledOnce();
});

it('paints the Antigravity account label as a real field', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'agy', name: 'Antigravity', signedIn: true, auth: 'login', accounts: [] }
  ]);
  render(Providers, { onmodels: () => {} });
  const label = await screen.findByLabelText('Account label');
  expect(label.className).toContain('field');
  expect(screen.getByText('Browser sign-in · Signed in')).toBeTruthy();
});

it('filters the available providers without an extra toggle', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    { id: 'openrouter', name: 'OpenRouter', signedIn: false, auth: 'key', accounts: [] },
    { id: 'exa', name: 'Exa', signedIn: false, auth: 'key', accounts: [] }
  ]);
  render(Providers, { onmodels: () => {} });
  const search = await screen.findByLabelText('Search providers');
  await fireEvent.input(search, { target: { value: 'open' } });
  expect(await screen.findByText('0 connected · 1 available')).toBeTruthy();
  expect(screen.queryByText('Exa')).toBeNull();
});

it('describes a saved key account without the bare tier', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([
    {
      id: 'openrouter',
      name: 'OpenRouter',
      signedIn: true,
      auth: 'key',
      accounts: [{ id: 'a1', label: 'OpenRouter API key', lastLogin: 0, signedIn: true, tier: 'Key' }]
    }
  ]);
  render(Providers, { onmodels: () => {} });
  expect(await screen.findByText('API key · Configured')).toBeTruthy();
  expect(screen.queryByText('Tier Key')).toBeNull();
});
it('shows per-million pricing for models that report a cost', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([]);
  vi.spyOn(api, 'listModels').mockResolvedValue([
    {
      id: 'anthropic/claude-sonnet',
      label: 'Claude Sonnet',
      provider: 'openrouter',
      kind: 'chat',
      source: 'remote',
      context_window: 200000,
      efforts: [],
      image_input: false,
      stale: false,
      updated_at: 1,
      cost: { inputPerM: 3, outputPerM: 15, cacheReadPerM: 0.3, cacheWritePerM: 3.75 }
    }
  ]);
  render(Providers, { onmodels: () => {} });
  expect(await screen.findByText('$3.00 in / $15.00 out per 1M')).toBeTruthy();
  expect(screen.getByText('anthropic/claude-sonnet')).toBeTruthy();
});
it('omits the pricing badge when a model has no cost', async () => {
  vi.spyOn(api, 'listProviders').mockResolvedValue([]);
  vi.spyOn(api, 'listModels').mockResolvedValue([
    {
      id: 'local/free',
      label: 'Free',
      provider: 'local',
      kind: 'chat',
      source: 'local',
      context_window: 0,
      efforts: [],
      image_input: false,
      stale: false,
      updated_at: 1
    }
  ]);
  render(Providers, { onmodels: () => {} });
  expect(await screen.findByText('local/free')).toBeTruthy();
  expect(screen.queryByText(/per 1M/)).toBeNull();
});
