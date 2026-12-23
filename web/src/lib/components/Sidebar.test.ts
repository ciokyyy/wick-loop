import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { setNavRuntime } from '$lib/nav';
import { viewPath } from '$lib/route';
import { pluginStore } from '$lib/plugins/store.svelte';
import { appsStore } from '$lib/apps/store.svelte';
import { registerSlotItem } from '$lib/plugins/slots.svelte';
import Sidebar from './Sidebar.svelte';

function resetPluginStore() {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  pluginStore.loading = false;
  pluginStore.error = null;
  pluginStore.generation = 0;
  appsStore.apps = [];
  appsStore.statuses = {};
  appsStore.loaded = false;
  appsStore.loading = false;
  appsStore.error = null;
}

beforeEach(resetPluginStore);
afterEach(() => {
  setNavRuntime(null);
  resetPluginStore();
});
const projects = [{ id: 'p1', name: 'wick-loop', root: '/root/projects/wick-loop', tools: [] }];

function runtime() {
  const calls = {
    startSession: vi.fn(),
    toggleSidebar: vi.fn(),
    openView: vi.fn(),
    openCache: vi.fn(),
    navigate: vi.fn(),
    openDesign: vi.fn(),
    openProjectSettings: vi.fn()
  };
  setNavRuntime({
    sidebarOpen: true,
    pluginsReady: true,
    current: null,
    activeProjectId: 'p1',
    activeProjectName: 'wick-loop',
    ...calls
  });
  return calls;
}

function props(extra = {}) {
  return {
    projects,
    projectId: 'p1',
    onselectproject: vi.fn(),
    onnew: vi.fn(),
    onnewproject: vi.fn(),
    oncollapse: vi.fn(),
    onsearch: vi.fn(),
    ...extra
  } as never;
}

it('starts a new session from the sidebar header and folds away from it', async () => {
  const onnew = vi.fn();
  const oncollapse = vi.fn();
  render(Sidebar, props({ onnew, oncollapse }));
  await fireEvent.click(screen.getByRole('button', { name: 'New session' }));
  expect(onnew).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByRole('button', { name: 'Hide sidebar' }));
  expect(oncollapse).toHaveBeenCalledTimes(1);
});

it('navigates from the footer and marks the current page', async () => {
  const calls = runtime();
  render(Sidebar, props({ active: 'usage' }));
  expect(screen.getByRole('button', { name: 'Usage' }).getAttribute('aria-current')).toBe('page');
  expect(screen.getByRole('button', { name: 'Settings' }).getAttribute('aria-current')).toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: 'Usage' }));
  expect(calls.navigate).toHaveBeenCalledWith(viewPath('p1', 'usage'));
  await fireEvent.click(screen.getByRole('button', { name: 'Providers' }));
  expect(calls.navigate).toHaveBeenCalledWith(viewPath('p1', 'providers'));
  await fireEvent.click(screen.getByRole('button', { name: 'Status' }));
  expect(calls.navigate).toHaveBeenCalledWith(viewPath('p1', 'status'));
  await fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  expect(calls.navigate).toHaveBeenCalledWith(viewPath('p1', 'settings'));
  await fireEvent.click(screen.getByRole('button', { name: 'Project settings' }));
  expect(calls.openProjectSettings).toHaveBeenCalledTimes(1);
});

it('collapses to a rail with project, new-session, palette and nav actions', async () => {
  const calls = runtime();
  const oncollapse = vi.fn();
  const onnew = vi.fn();
  const onselectproject = vi.fn();
  const onsearch = vi.fn();
  render(Sidebar, props({ collapsed: true, oncollapse, onnew, onselectproject, onsearch }));
  expect(screen.getByRole('navigation', { name: 'Global navigation' }).className).toContain('flex-col');
  await fireEvent.click(screen.getByRole('button', { name: 'Show sidebar' }));
  expect(oncollapse).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByRole('button', { name: 'wick-loop' }));
  expect(onselectproject).toHaveBeenCalledWith('p1');
  await fireEvent.click(screen.getByRole('button', { name: 'New session' }));
  expect(onnew).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByRole('button', { name: 'Command palette' }));
  expect(onsearch).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByRole('button', { name: 'Usage' }));
  expect(calls.navigate).toHaveBeenCalledWith(viewPath('p1', 'usage'));
});

it('keeps the global navigation in one compact dock', () => {
  runtime();
  render(Sidebar, props({ active: 'status' }));
  const dock = screen.getByRole('navigation', { name: 'Global navigation' });
  expect(dock.className).toContain('h-11');
  expect(screen.getByRole('button', { name: 'Status' }).getAttribute('aria-current')).toBe('page');
});

it('shows Design and hides it reactively when plugin.craft is disabled', async () => {
  const calls = runtime();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.craft', kind: 'builtin', enabled: true, devMode: false, active: true,
    state: 'running', generation: 0, error: null, manifest: null
  }];
  render(Sidebar, props());
  await fireEvent.click(screen.getByRole('button', { name: 'Design' }));
  expect(calls.openDesign).toHaveBeenCalledTimes(1);
  pluginStore.plugins = [{ ...pluginStore.plugins[0], enabled: false }];
  flushSync();
  expect(screen.queryByRole('button', { name: 'Design' })).toBeNull();
});

it('renders slot-contributed sidebar items and routes their open and href actions', async () => {
  const calls = runtime();
  const open = vi.fn();
  const opened = registerSlotItem('sidebar.nav', {
    id: 'core.sidebar.demo-open', pluginId: 'core', order: 70, label: 'Demo open', icon: 'terminal', open
  });
  const linked = registerSlotItem('sidebar.nav', {
    id: 'core.sidebar.demo-link', pluginId: 'core', order: 80, label: 'Demo link', icon: 'plug',
    href: (projectId) => `/p/${projectId}/plugin/demo`
  });
  try {
    render(Sidebar, props());
    await fireEvent.click(screen.getByRole('button', { name: 'Demo open' }));
    expect(open).toHaveBeenCalledTimes(1);
    await fireEvent.click(screen.getByRole('button', { name: 'Demo link' }));
    expect(calls.navigate).toHaveBeenCalledWith('/p/p1/plugin/demo');
  } finally {
    linked();
    opened();
  }
  flushSync();
  expect(screen.queryByRole('button', { name: 'Demo link' })).toBeNull();
});

it('lists enabled Apps with a Throttled badge and archive action', () => {
  runtime();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'smoke-app-default', kind: 'external', enabled: true, devMode: false, active: true,
    state: 'running', generation: 1, error: null, appProjectId: 'ap1', throttled: true,
    manifest: {
      title: 'Smoke App Default', version: '1.0.0', capabilities: [], hasDevUrl: false, hasMcp: false, hasServer: true,
      ui: { entry: 'ui/app.mjs' },
      app: { title: 'Smoke App Default', icon: 'sparkles', entry: 'ui/app.mjs', layout: 'default' }
    }
  } as never];
  appsStore.apps = [{ id: 'ap1', name: 'Smoke App Default', root: '/tmp/ap1', kind: 'app', appPluginId: 'smoke-app-default', tools: [] } as never];
  appsStore.loaded = true;
  render(Sidebar, props());
  const section = screen.getByRole('region', { name: 'Apps' });
  expect(section.textContent).toContain('Smoke App Default');
  expect(screen.getByRole('link', { name: /Smoke App Default/ }).getAttribute('href')).toBe('/apps/smoke-app-default');
  expect(screen.getByText('Throttled')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Archive all + disable' })).toBeTruthy();
});
