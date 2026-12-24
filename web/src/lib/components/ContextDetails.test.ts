import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto, UsageRecord } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import ContextDetails from './ContextDetails.svelte';

const entry = (enabled: boolean): PluginStatusDto => ({
  id: 'plugin.cache', kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry(true)];
});

afterEach(() => {
  vi.restoreAllMocks();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});


it('opens the Session cache page from the context details', async () => {
  const oncache = vi.fn();
  render(ContextDetails, { used: 1000, size: 200000, oncache });
  await fireEvent.click(screen.getByRole('button', { name: 'Prompt cache' }));
  expect(oncache).toHaveBeenCalledOnce();
});

it('shows the Session cache hit rate in the ring', async () => {
  const row = (seq: number, cached: number, creation: number, fresh: number): UsageRecord => ({
    seq, at: seq * 1000, inputTokens: cached + creation + fresh, freshInputTokens: fresh,
    cachedTokens: cached, cacheCreationTokens: creation, outputTokens: 20, hitPercent: null, fold: false
  });
  vi.spyOn(api, 'sessionUsage').mockResolvedValue([row(1, 0, 1000, 200), row(2, 900, 0, 100)]);
  render(ContextDetails, { sessionId: 's1', used: 1000, size: 200000 });
  await waitFor(() => expect(screen.getByTestId('cache-ring').getAttribute('aria-label')).toBe('Prompt cache hit 41%'));
});

it('labels a context segment with its share of the estimate', () => {
  const breakdown = {
    system: 500, toolDefinitions: 200, toolCalls: 100, toolResults: 100,
    compression: 50, conversation: 50, images: 0, imageCount: 0, estimatedTokens: 1000
  };
  const view = render(ContextDetails, { used: 1000, size: 200000, breakdown });
  expect(screen.getByTestId('context-bar')).toBeTruthy();
  const shares = [...view.container.querySelectorAll('dd')].map((dd) => dd.textContent?.replace(/\s+/g, ' ').trim());
  expect(shares).toContain('≈ 500 · 50%');
  expect(shares).toContain('≈ 50 · 5%');
});

it('skips session usage and hides cache UI when plugin.cache is disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry(false)];
  const usage = vi.spyOn(api, 'sessionUsage').mockResolvedValue([]);
  const oncache = vi.fn();
  try {
    const view = render(ContextDetails, { sessionId: 's1', used: 1000, size: 200000, oncache });
    await Promise.resolve();
    expect(usage).not.toHaveBeenCalled();
    expect(view.queryByTestId('cache-ring')).toBeNull();
    expect(view.queryByRole('button', { name: 'Prompt cache' })).toBeNull();
  } finally {
    pluginStore.loaded = false;
    pluginStore.plugins = [];
    usage.mockRestore();
  }
});

it('waits for plugin loading before requesting session usage', async () => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  const usage = vi.spyOn(api, 'sessionUsage').mockResolvedValue([]);
  render(ContextDetails, { sessionId: 's1', used: 1000, size: 200000 });
  await Promise.resolve();
  expect(usage).not.toHaveBeenCalled();
  expect(screen.queryByTestId('cache-ring')).toBeNull();
  pluginStore.loaded = true;
  pluginStore.plugins = [entry(true)];
  await waitFor(() => expect(usage).toHaveBeenCalledWith('s1', 200));
  await waitFor(() => expect(screen.getByTestId('cache-ring')).toBeTruthy());
});

it('shows compressed blocks without a nested scroll region', async () => {
  vi.spyOn(api, 'sessionUsage').mockResolvedValue([]);
  vi.spyOn(api, 'sessionBlocks').mockResolvedValue({
    blocks: [{ blockId: 'b1', topic: 'Old turn', summary: 'Summary', turnCount: 1, origTokens: 100, summaryTokens: 20, restored: false }],
    totalSavedTokens: 80
  } as never);
  render(ContextDetails, { sessionId: 's1', used: 1000, size: 200000 });
  expect(await screen.findByText('Old turn')).toBeTruthy();
  expect(screen.queryByRole('region', { name: 'Compressed blocks' })).toBeNull();
});

it('formats token counts with en-US separators', () => {
  const view = render(ContextDetails, { used: 92626, size: 200000 });
  expect(view.container.textContent).toContain('92,626');
  expect(view.container.textContent).not.toContain('92.626');
});
