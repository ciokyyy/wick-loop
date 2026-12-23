import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PluginStatusDto, Project, Session } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import { syncProjectCommands } from '$lib/plugins/builtins';
import { resolveSlot } from '$lib/plugins/slots.svelte';
import { builtinNav, projectCommand, setNavRuntime, type NavRuntime } from './nav';
import layoutSource from '../routes/+layout.svelte?raw';
import sidebarSource from './components/Sidebar.svelte?raw';

const entry = (id: string, enabled = true): PluginStatusDto => ({
  id,
  kind: 'builtin',
  enabled,
  devMode: false,
  active: true,
  state: 'running',
  generation: 0,
  error: null,
  manifest: null
});

const projects = [
  { id: 'p1', name: 'Alpha', root: '/alpha', tools: [] },
  { id: 'p2', name: 'Beta', root: '/beta', tools: [] }
] as Project[];

const session = { id: 's1', projectId: 'p1', title: 'Feed fixture' } as Session;

type TestRuntime = { -readonly [K in keyof NavRuntime]: NavRuntime[K] };

function makeRuntime(): TestRuntime {
  return {
    sidebarOpen: true,
    pluginsReady: true,
    current: session,
    activeProjectId: 'p1',
    activeProjectName: 'Alpha',
    startSession: vi.fn(),
    toggleSidebar: vi.fn(),
    openView: vi.fn(),
    openCache: vi.fn(),
    navigate: vi.fn(),
    openDesign: vi.fn(),
    openProjectSettings: vi.fn()
  };
}

let runtime: ReturnType<typeof makeRuntime>;

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [
    'plugin.usage',
    'plugin.status',
    'plugin.craft',
    'plugin.skills',
    'plugin.spec',
    'plugin.cache'
  ].map((id) => entry(id));
  runtime = makeRuntime();
  setNavRuntime(runtime);
});

afterEach(() => {
  setNavRuntime(null);
  runtime = makeRuntime();
  vi.restoreAllMocks();
});

describe('built-in navigation slots', () => {
  it('resolves every built-in sidebar, settings, project and palette entry through slots', () => {
    const sidebarIds = resolveSlot('sidebar.nav').map((item) => item.id);
    expect(sidebarIds).toEqual([
      'core.sidebar.usage',
      'core.sidebar.providers',
      'core.sidebar.status',
      'core.sidebar.design',
      'core.sidebar.project',
      'core.sidebar.settings'
    ]);
    expect(builtinNav.sidebar.every((item) => sidebarIds.includes(item.id))).toBe(true);

    const settingsIds = resolveSlot('settings.tabs').map((item) => item.id);
    expect(settingsIds).toEqual([
      'core.settings.settings',
      'core.settings.providers',
      'core.settings.usage',
      'core.settings.status',
      'core.settings.prompts',
      'core.settings.plugins'
    ]);
    expect(builtinNav.settingsTabs.every((item) => settingsIds.includes(item.id))).toBe(true);

    const projectIds = resolveSlot('project.tabs').map((item) => item.id);
    expect(projectIds).toEqual([
      'core.project.general',
      'core.project.rules',
      'core.project.mcp',
      'core.project.env',
      'core.project.secrets',
      'core.project.skills'
    ]);
    expect(builtinNav.projectTabs.every((item) => projectIds.includes(item.id))).toBe(true);

    const commandIds = resolveSlot('commandPalette.commands').map((item) => item.id);
    expect(builtinNav.commands.every((item) => commandIds.includes(item.id))).toBe(true);
    const commands = resolveSlot('commandPalette.commands').map((item) => [item.group, item.label]);
    expect(commands).toEqual([
      ['Actions', 'New session'],
      ['Actions', 'Hide sidebar'],
      ['Actions', 'Reload app'],
      ['Actions', 'Copy Session link'],
      ['Views', 'Open Spec'],
      ['Views', 'Open Cache'],
      ['Views', 'Status'],
      ['Views', 'Usage'],
      ['Views', 'Providers'],
      ['Views', 'Settings'],
      ['Views', 'Design Canvas'],
      ['Project', 'Project general'],
      ['Project', 'Project rules'],
      ['Project', 'Tools'],
      ['Project', 'Environment'],
      ['Project', 'Project Skills']
    ]);
  });

  it('honors plugin enablement gates for sidebar, tabs and palette commands', () => {
    runtime.sidebarOpen = false;
    const sidebarCommand = resolveSlot('commandPalette.commands').find((item) => item.id === 'core.command.sidebar');
    expect(sidebarCommand?.label).toBe('Show sidebar');
    runtime.sidebarOpen = true;
    expect(sidebarCommand?.label).toBe('Hide sidebar');
    sidebarCommand?.run();
    expect(runtime.toggleSidebar).toHaveBeenCalledTimes(1);

    const disable = (id: string) => {
      pluginStore.plugins = pluginStore.plugins.map((plugin) =>
        plugin.id === id ? { ...plugin, enabled: false } : plugin
      );
    };
    disable('plugin.usage');
    disable('plugin.status');
    disable('plugin.craft');
    disable('plugin.skills');
    disable('plugin.spec');
    disable('plugin.cache');

    expect(resolveSlot('sidebar.nav').map((item) => item.id)).toEqual([
      'core.sidebar.providers',
      'core.sidebar.project',
      'core.sidebar.settings'
    ]);
    expect(resolveSlot('settings.tabs').map((item) => item.id)).toEqual([
      'core.settings.settings',
      'core.settings.providers',
      'core.settings.prompts',
      'core.settings.plugins'
    ]);
    expect(resolveSlot('project.tabs').map((item) => item.id)).toEqual([
      'core.project.general',
      'core.project.rules',
      'core.project.mcp',
      'core.project.env',
      'core.project.secrets'
    ]);
    expect(resolveSlot('commandPalette.commands').map((item) => item.id)).toEqual([
      'core.command.new',
      'core.command.sidebar',
      'core.command.reload',
      'core.command.copy-link',
      'core.command.providers',
      'core.command.settings',
      'core.command.tab-general',
      'core.command.tab-rules',
      'core.command.tab-mcp',
      'core.command.tab-env'
    ]);
  });

  it('resolves project switch commands outside the active project and cleans them up', () => {
    const cleanup = syncProjectCommands(projects, 'p1');
    const command = resolveSlot('commandPalette.commands').find((item) => item.id === 'core.command.project-p2');
    expect(command).toMatchObject({ label: 'Beta', group: 'Projects', hint: '/beta', icon: 'folder-closed' });
    expect(resolveSlot('commandPalette.commands').some((item) => item.id === 'core.command.project-p1')).toBe(false);
    command?.run();
    expect(runtime.navigate).toHaveBeenCalledWith('/p/p2/project/general');
    cleanup();
    expect(resolveSlot('commandPalette.commands').some((item) => item.id === 'core.command.project-p2')).toBe(false);
    expect(projectCommand(projects[1]).when?.()).toBe(true);
  });

  it('requires the layout navigation runtime for contextual commands', () => {
    setNavRuntime(null);
    expect(resolveSlot('commandPalette.commands')).toEqual([]);
    expect(projectCommand(projects[1]).when?.()).toBe(false);
  });

  it('keeps layout palette commands and Sidebar slot rendering out of the route files', () => {
    expect(layoutSource).not.toMatch(/paletteCommands|commandPlugin|commandEnabled/);
    expect(sidebarSource).toMatch(/from '\.\/NavRail\.svelte'/);
    expect(sidebarSource).not.toMatch(/resolveSlot|plugins\/builtins|plugins\/types/);
    expect(sidebarSource).not.toMatch(/\bsessions:/);
  });
});
