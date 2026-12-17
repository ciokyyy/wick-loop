import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import SettingsMenu from './SettingsMenu.svelte';

const props = {
  onsettings: vi.fn(),
  onproject: vi.fn(),
  onproviders: vi.fn(),
  onusage: vi.fn(),
  onstatus: vi.fn()
};

const entry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

it('hides Usage and Status when their plugins are disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', false), entry('plugin.status', false)];
  render(SettingsMenu, props);
  await fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).queryByRole('button', { name: 'Usage' })).toBeNull();
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).queryByRole('button', { name: 'Status' })).toBeNull();
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Providers' })).toBeTruthy();
});

it('shows Usage and Status when their plugins are enabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', true), entry('plugin.status', true)];
  render(SettingsMenu, props);
  await fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Usage' })).toBeTruthy();
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Status' })).toBeTruthy();
});
