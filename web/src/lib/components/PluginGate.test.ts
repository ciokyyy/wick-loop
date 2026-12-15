import { render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, expect, it } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import PluginGate from './PluginGate.svelte';

const child = createRawSnippet(() => ({ render: () => '<p>gated content</p>' }));

const entry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

it('waits for the plugin list, then renders children only when enabled', async () => {
  const view = render(PluginGate, {
    pluginId: 'plugin.usage',
    title: 'Usage is disabled',
    description: 'Enable plugin.usage.',
    children: child
  });
  expect(screen.getByRole('status').textContent).toContain('Loading');
  expect(view.queryByText('gated content')).toBeNull();

  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', true)];
  await waitFor(() => expect(screen.getByText('gated content')).toBeTruthy());
});

it('shows the empty state when disabled and reacts when the plugin toggles', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', false)];
  const view = render(PluginGate, {
    pluginId: 'plugin.usage',
    title: 'Usage is disabled',
    description: 'Enable plugin.usage.',
    children: child
  });
  const empty = view.container.querySelector('wick-empty-state');
  expect(empty?.getAttribute('title')).toBe('Usage is disabled');
  expect(empty?.getAttribute('description')).toBe('Enable plugin.usage.');
  expect(view.queryByText('gated content')).toBeNull();

  pluginStore.plugins = [entry('plugin.usage', true)];
  await waitFor(() => expect(screen.getByText('gated content')).toBeTruthy());
  pluginStore.plugins = [entry('plugin.usage', false)];
  await waitFor(() => expect(view.queryByText('gated content')).toBeNull());
});
