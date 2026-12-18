import { render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import LayoutTemplate from '@lucide/svelte/icons/layout-template';
import Plug from '@lucide/svelte/icons/plug';
import { clearPluginSlots, hideSlotItem, registerSlotItem, replaceSlotItem, resolveSlot } from './slots.svelte';
import { syncExternalPluginSlots } from './builtins';
import { pluginStore } from './store.svelte';
import { resolveIcon } from './types';
import SessionSplitPane from '$lib/components/SessionSplitPane.svelte';

const entry = (id: string, patch: Partial<PluginStatusDto> = {}): PluginStatusDto => ({
  id,
  kind: 'builtin',
  enabled: true,
  devMode: false,
  active: true,
  state: 'running',
  generation: 0,
  error: null,
  manifest: null,
  ...patch
});

const ids = (slot: Parameters<typeof resolveSlot>[0], pluginId?: string) =>
  resolveSlot(slot).filter((item) => !pluginId || item.pluginId === pluginId).map((item) => item.id);

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [
    entry('plugin.design', { kind: 'builtin', enabled: true }),
    entry('plugin.usage', { kind: 'builtin', enabled: true }),
    entry('plugin.status', { kind: 'builtin', enabled: true }),
    entry('plugin.skills', { kind: 'builtin', enabled: true }),
    entry('plugin.alpha', { kind: 'builtin', enabled: true }),
    entry('plugin.ext', { kind: 'external', enabled: true })
  ];
  clearPluginSlots('plugin.alpha');
  clearPluginSlots('plugin.ext');
  clearPluginSlots('plugin.design');
  syncExternalPluginSlots([]);
});

afterEach(() => {
  clearPluginSlots('plugin.alpha');
  clearPluginSlots('plugin.ext');
  clearPluginSlots('plugin.design');
  syncExternalPluginSlots([]);
  vi.restoreAllMocks();
});

describe('slot registry', () => {
  it('adds items, filters when, and sorts stably by order then registration', () => {
    const late = registerSlotItem('session.rightPanel', { id: 'alpha.late', pluginId: 'plugin.alpha', order: 20, title: 'Late', icon: 'plug' });
    const early = registerSlotItem('session.rightPanel', { id: 'alpha.early', pluginId: 'plugin.alpha', order: 10, title: 'Early', icon: 'plug' });
    registerSlotItem('session.rightPanel', { id: 'alpha.tie', pluginId: 'plugin.alpha', order: 10, title: 'Tie', icon: 'plug' });
    registerSlotItem('session.rightPanel', { id: 'alpha.hidden', pluginId: 'plugin.alpha', order: 0, when: () => false, title: 'Hidden', icon: 'plug' });
    expect(ids('session.rightPanel', 'plugin.alpha')).toEqual(['alpha.early', 'alpha.tie', 'alpha.late']);
    early();
    expect(ids('session.rightPanel', 'plugin.alpha')).toEqual(['alpha.tie', 'alpha.late']);
    late();
    expect(ids('session.rightPanel', 'plugin.alpha')).toEqual(['alpha.tie']);
  });

  it('registers the built-in Issues panel without a mobile tab', () => {
    const panel = resolveSlot('session.rightPanel').find((item) => item.id === 'issues');
    expect(panel).toMatchObject({ pluginId: 'core', title: 'Issues', icon: 'file-text', order: 200 });
    expect(panel?.mobile).toBeUndefined();
    expect(panel?.component).toBeTruthy();
  });

  it('hides and replaces by target id and returns disposers', () => {
    registerSlotItem('session.rightPanel', { id: 'alpha.panel', pluginId: 'plugin.alpha', order: 10, title: 'Panel', icon: 'plug' });
    const unhide = hideSlotItem('session.rightPanel', 'plugin.ext', 'alpha.panel');
    expect(ids('session.rightPanel')).toEqual(['issues']);
    unhide();
    expect(ids('session.rightPanel')).toEqual(['alpha.panel', 'issues']);
    const unreplace = replaceSlotItem('session.rightPanel', 'plugin.design', 'alpha.panel', {
      id: 'alpha.panel', pluginId: 'plugin.design', order: 10, title: 'Replaced', icon: 'sparkles'
    });
    expect(resolveSlot('session.rightPanel')[0].title).toBe('Replaced');
    unreplace();
    expect(resolveSlot('session.rightPanel')[0].title).toBe('Panel');
    const hiddenReplace = replaceSlotItem('session.rightPanel', 'plugin.design', 'alpha.panel', {
      id: 'alpha.panel', pluginId: 'plugin.design', order: 10, when: () => false, title: 'Hidden replace', icon: 'sparkles'
    });
    expect(ids('session.rightPanel')).toEqual(['issues']);
    hiddenReplace();
  });

  it('rejects replace from an external plugin and warns when two built-ins conflict', () => {
    const external = replaceSlotItem('sidebar.nav', 'plugin.ext', 'core.sidebar.usage', {
      id: 'core.sidebar.usage', pluginId: 'plugin.ext', order: 1, label: 'Ext', icon: 'plug'
    });
    expect(resolveSlot('sidebar.nav').find((item) => item.id === 'core.sidebar.usage')?.pluginId).toBe('plugin.usage');
    external();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    replaceSlotItem('sidebar.nav', 'plugin.design', 'core.sidebar.usage', {
      id: 'core.sidebar.usage', pluginId: 'plugin.design', order: 1, label: 'First', icon: 'sparkles'
    });
    replaceSlotItem('sidebar.nav', 'plugin.alpha', 'core.sidebar.usage', {
      id: 'core.sidebar.usage', pluginId: 'plugin.alpha', order: 1, label: 'Last', icon: 'plug'
    });
    expect(resolveSlot('sidebar.nav').find((item) => item.id === 'core.sidebar.usage')?.label).toBe('Last');
    expect(warn).toHaveBeenCalled();
  });

  it('drops add, hide, and replace entries from a disabled plugin', () => {
    registerSlotItem('session.rightPanel', { id: 'alpha.panel', pluginId: 'plugin.alpha', order: 10, title: 'Panel', icon: 'plug' });
    registerSlotItem('session.rightPanel', { id: 'ext.panel', pluginId: 'plugin.ext', order: 20, title: 'Ext', icon: 'plug' });
    hideSlotItem('session.rightPanel', 'plugin.alpha', 'ext.panel');
    replaceSlotItem('sidebar.nav', 'plugin.alpha', 'core.sidebar.status', {
      id: 'core.sidebar.status', pluginId: 'plugin.alpha', order: 30, label: 'Status Plus', icon: 'activity'
    });
    expect(ids('session.rightPanel')).toEqual(['alpha.panel', 'issues']);
    expect(resolveSlot('sidebar.nav').some((item) => item.label === 'Status Plus')).toBe(true);
    pluginStore.plugins = pluginStore.plugins.map((plugin) => plugin.id === 'plugin.alpha' ? { ...plugin, enabled: false } : plugin);
    expect(ids('session.rightPanel')).toEqual(['ext.panel', 'issues']);
    expect(resolveSlot('session.rightPanel')[0].title).toBe('Ext');
    const status = resolveSlot('sidebar.nav').find((item) => item.id === 'core.sidebar.status');
    expect(status?.label).toBe('Status');
  });

  it('clears every add, hide, and replace entry for a plugin', () => {
    registerSlotItem('session.rightPanel', { id: 'alpha.one', pluginId: 'plugin.alpha', order: 10, title: 'One', icon: 'plug' });
    registerSlotItem('session.rightPanel', { id: 'ext.one', pluginId: 'plugin.ext', order: 10, title: 'Ext', icon: 'plug' });
    hideSlotItem('session.rightPanel', 'plugin.alpha', 'ext.one');
    replaceSlotItem('sidebar.nav', 'plugin.alpha', 'core.sidebar.usage', {
      id: 'core.sidebar.usage', pluginId: 'plugin.alpha', order: 1, label: 'Usage Plus', icon: 'chart-column'
    });
    clearPluginSlots('plugin.alpha');
    expect(ids('session.rightPanel')).toEqual(['ext.one', 'issues']);
    expect(resolveSlot('sidebar.nav').find((item) => item.id === 'core.sidebar.usage')?.label).toBe('Usage');
  });

  it('hides usage and status surfaces when their plugins are disabled', () => {
    pluginStore.plugins = pluginStore.plugins.map((plugin) =>
      plugin.id === 'plugin.usage' || plugin.id === 'plugin.status' ? { ...plugin, enabled: false } : plugin
    );
    expect(ids('sidebar.nav')).not.toContain('core.sidebar.usage');
    expect(ids('sidebar.nav')).not.toContain('core.sidebar.status');
    expect(ids('settings.tabs')).not.toContain('core.settings.usage');
    expect(ids('settings.tabs')).not.toContain('core.settings.status');
  });

  it('resolves the fixed icon allow-map with Plug fallback', () => {
    expect(resolveIcon('layout')).toBe(LayoutTemplate);
    expect(resolveIcon('panel-right')).not.toBe(Plug);
    expect(resolveIcon('unknown-icon')).toBe(Plug);
    expect(resolveIcon()).toBe(Plug);
  });

  it('syncs enabled external ui slot declarations and clears stale ones', () => {
    const demo = entry('demo-panel', {
      kind: 'external',
      enabled: true,
      manifest: {
        title: 'Demo Panel',
        version: '1.0.0',
        capabilities: [],
        hasServer: true,
        hasDevUrl: false,
        hasMcp: false,
        ui: {
          entry: 'ui/panel.mjs',
          css: 'ui/panel.css',
          slots: [
            { slot: 'session.rightPanel', id: 'demo-panel.inspector', label: 'Demo Inspector', icon: 'panel-right', defaultWidth: 420 },
            { slot: 'sidebar.nav', id: 'demo-panel.nav', label: 'Demo Nav', icon: 'layers' },
            { slot: 'page.view', id: 'demo-panel.view', label: 'Demo View', icon: 'code' },
            { slot: 'session.header.actions', id: 'demo-panel.action', label: 'Demo Action', icon: 'wrench' },
            { slot: 'commandPalette.commands', id: 'demo-panel.cmd', label: 'Demo Command', icon: 'terminal', hint: 'demo' },
            { slot: 'unknown.slot', id: 'demo-panel.bogus', label: 'Bogus', icon: 'plug' }
          ]
        }
      }
    });
    pluginStore.plugins = [...pluginStore.plugins, demo];
    syncExternalPluginSlots(pluginStore.plugins);
    const panel = resolveSlot('session.rightPanel').find((item) => item.id === 'demo-panel.inspector');
    expect(panel).toMatchObject({
      pluginId: 'demo-panel', title: 'Demo Inspector', icon: 'panel-right', defaultWidth: 420,
      externalPluginId: 'demo-panel', entry: 'ui/panel.mjs', css: 'ui/panel.css'
    });
    const nav = resolveSlot('sidebar.nav').find((item) => item.id === 'demo-panel.nav');
    expect(nav?.href?.('p1')).toBe('/p/p1/plugin/demo-panel');
    expect(resolveSlot('page.view').some((item) => item.id === 'demo-panel.view' && item.externalPluginId === 'demo-panel')).toBe(true);
    const action = resolveSlot('session.header.actions').find((item) => item.id === 'demo-panel.action');
    expect(action).toMatchObject({ pluginId: 'demo-panel', label: 'Demo Action', icon: 'wrench' });
    const command = resolveSlot('commandPalette.commands').find((item) => item.id === 'demo-panel.cmd');
    expect(command).toMatchObject({ pluginId: 'demo-panel', label: 'Demo Command', group: 'Plugins', hint: 'demo', icon: 'terminal' });
    const slots = ['sidebar.nav', 'page.view', 'session.rightPanel', 'session.header.actions', 'commandPalette.commands'] as const;
    for (const slot of slots) {
      expect(resolveSlot(slot).some((item) => item.id === 'demo-panel.bogus')).toBe(false);
    }
    const listener = vi.fn();
    window.addEventListener('wick:plugin-action', listener);
    try {
      action?.run();
      command?.run();
    } finally {
      window.removeEventListener('wick:plugin-action', listener);
    }
    expect(listener).toHaveBeenCalledTimes(2);
    expect(listener.mock.calls[0][0].detail).toEqual({ pluginId: 'demo-panel', id: 'demo-panel.action' });
    expect(listener.mock.calls[1][0].detail).toEqual({ pluginId: 'demo-panel', id: 'demo-panel.cmd' });
    pluginStore.plugins = pluginStore.plugins.map((plugin) => plugin.id === 'demo-panel' ? { ...plugin, enabled: false } : plugin);
    syncExternalPluginSlots(pluginStore.plugins);
    expect(resolveSlot('session.rightPanel').some((item) => item.pluginId === 'demo-panel')).toBe(false);
    expect(resolveSlot('sidebar.nav').some((item) => item.pluginId === 'demo-panel')).toBe(false);
    expect(resolveSlot('session.header.actions').some((item) => item.pluginId === 'demo-panel')).toBe(false);
    expect(resolveSlot('commandPalette.commands').some((item) => item.pluginId === 'demo-panel')).toBe(false);
  });

  it('hides the project Skills tab when plugin.skills is disabled', () => {
    expect(ids('project.tabs')).toContain('core.project.skills');
    pluginStore.plugins = pluginStore.plugins.map((plugin) =>
      plugin.id === 'plugin.skills' ? { ...plugin, enabled: false } : plugin
    );
    expect(ids('project.tabs')).not.toContain('core.project.skills');
  });
  it('keeps a percent defaultWidth and ignores malformed values', async () => {
    const demo = entry('width-panel', {
      kind: 'external',
      enabled: true,
      manifest: {
        title: 'Width Panel',
        version: '1.0.0',
        capabilities: [],
        hasServer: true,
        hasDevUrl: false,
        hasMcp: false,
        ui: {
          slots: [
            { slot: 'session.rightPanel', id: 'width.percent', label: 'Percent', defaultWidth: '50%' },
            { slot: 'session.rightPanel', id: 'width.text', label: 'Text', defaultWidth: 'abc' },
            { slot: 'session.rightPanel', id: 'width.over', label: 'Over', defaultWidth: '150%' },
            { slot: 'session.rightPanel', id: 'width.mobile', label: 'Mobile', mobile: 'tab' },
            { slot: 'session.rightPanel', id: 'width.bad-mobile', label: 'Bad mobile', mobile: 'drawer' },
            { slot: 'session.rightPanel', id: 'width.frameless', label: 'Frameless', frameless: true },
            { slot: 'session.rightPanel', id: 'width.false-frameless', label: 'Not frameless', frameless: false }
          ]
        }
      }
    });
    pluginStore.plugins = [...pluginStore.plugins, demo];
    syncExternalPluginSlots(pluginStore.plugins);
    const slotted = resolveSlot('session.rightPanel').filter((item) => item.pluginId === 'width-panel');
    expect(slotted.find((item) => item.id === 'width.percent')?.defaultWidth).toBe('50%');
    expect(slotted.find((item) => item.id === 'width.text')?.defaultWidth).toBeUndefined();
    expect(slotted.find((item) => item.id === 'width.over')?.defaultWidth).toBeUndefined();
    expect(slotted.find((item) => item.id === 'width.mobile')?.mobile).toBe('tab');
    expect(slotted.find((item) => item.id === 'width.bad-mobile')?.mobile).toBeUndefined();
    expect(slotted.find((item) => item.id === 'width.frameless')?.frameless).toBe(true);
    expect(slotted.find((item) => item.id === 'width.false-frameless')?.frameless).toBeUndefined();
    const invalid = slotted.find((item) => item.id === 'width.text');
    if (!invalid) throw new Error('missing malformed panel');
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 1000 });
    const children = createRawSnippet(() => ({ render: () => '<p>main</p>' }));
    const view = render(SessionSplitPane, { open: true, panels: [invalid], activeId: invalid.id, children });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () =>
      ({ width: 1000, height: 800, top: 0, left: 0, right: 1000, bottom: 800, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect;
    await waitFor(() => {
      expect(screen.getByTestId('right-panel').getAttribute('style')).toMatch(/--resizable-panel-size:\s*42(?:\.0+)?%/);
    });
  });
});
