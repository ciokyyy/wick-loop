import type { PluginStatusDto, Project } from '$lib/api/types';
import DocsPanel from '$lib/components/DocsPanel.svelte';
import { pluginPath } from '$lib/route';
import { builtinNav, projectCommand } from '$lib/nav';
import { clearPluginSlots, registerSlotItem } from './slots.svelte';
import {
  parsePanelPercent,
  type ActionSlotItem,
  type IconName,
  type RightPanelItem
} from './types';

for (const item of builtinNav.sidebar) registerSlotItem('sidebar.nav', item);
for (const item of builtinNav.settingsTabs) registerSlotItem('settings.tabs', item);
for (const item of builtinNav.projectTabs) registerSlotItem('project.tabs', item);
for (const item of builtinNav.commands) registerSlotItem('commandPalette.commands', item);

let projectDisposers: (() => void)[] = [];
export function syncProjectCommands(projects: Project[], activeProjectId: string | null): () => void {
  for (const dispose of projectDisposers) dispose();
  const disposers = projects
    .filter((project) => project.id !== activeProjectId)
    .map((project) => registerSlotItem('commandPalette.commands', projectCommand(project)));
  projectDisposers = disposers;
  return () => {
    for (const dispose of disposers) dispose();
    if (projectDisposers === disposers) projectDisposers = [];
  };
}
registerSlotItem('session.rightPanel', {
  id: 'docs',
  pluginId: 'core',
  order: 200,
  title: 'Docs',
  icon: 'file-text',
  component: DocsPanel,
  mobile: 'tab'
});

type UiSlotDeclaration = {
  slot: string;
  id: string;
  label?: string;
  title?: string;
  icon?: string;
  order?: number;
  defaultWidth?: unknown;
  mobile?: unknown;
  frameless?: unknown;
  group?: string;
  hint?: string;
};

type PluginUi = {
  entry?: string;
  css?: string;
  slots?: UiSlotDeclaration[];
};

const EXTERNAL_SLOTS = new Set([
  'sidebar.nav',
  'page.view',
  'session.rightPanel',
  'session.header.actions',
  'commandPalette.commands'
]);

let syncedIds = new Set<string>();

function asUi(value: unknown): PluginUi | null {
  if (!value || typeof value !== 'object') return null;
  return value as PluginUi;
}

function eventRunner(pluginId: string, declId: string): () => void {
  return () => window.dispatchEvent(new CustomEvent('wick:plugin-action', { detail: { pluginId, id: declId } }));
}

function panelDefaultWidth(value: unknown): RightPanelItem['defaultWidth'] | undefined {
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  return parsePanelPercent(value) !== null ? (value as RightPanelItem['defaultWidth']) : undefined;
}

function registerExternalDecl(
  plugin: PluginStatusDto,
  ui: PluginUi,
  decl: UiSlotDeclaration,
  index: number
) {
  const pluginId = plugin.id;
  const order = typeof decl.order === 'number' ? decl.order : 100 + index * 10;
  const label = decl.label ?? decl.title ?? plugin.manifest?.title ?? pluginId;
  const icon = (decl.icon ?? 'plug') as IconName;
  const shared = { id: decl.id, pluginId, order };
  if (decl.slot === 'sidebar.nav') {
    registerSlotItem('sidebar.nav', { ...shared, label, icon, href: (projectId) => pluginPath(projectId, pluginId) });
  } else if (decl.slot === 'page.view') {
    registerSlotItem('page.view', { ...shared, view: decl.id, title: label, externalPluginId: pluginId, entry: ui.entry, css: ui.css });
  } else if (decl.slot === 'session.rightPanel') {
    registerSlotItem('session.rightPanel', {
      ...shared, title: label, icon, defaultWidth: panelDefaultWidth(decl.defaultWidth),
      mobile: decl.mobile === 'tab' ? 'tab' : undefined,
      frameless: decl.frameless === true ? true : undefined,
      externalPluginId: pluginId, entry: ui.entry, css: ui.css
    });
  } else if (decl.slot === 'session.header.actions') {
    registerSlotItem('session.header.actions', { ...shared, label, icon, run: eventRunner(pluginId, decl.id) });
  } else if (decl.slot === 'commandPalette.commands') {
    registerSlotItem('commandPalette.commands', {
      ...shared, label, group: decl.group ?? 'Plugins', hint: decl.hint,
      icon: decl.icon as IconName | undefined, run: eventRunner(pluginId, decl.id)
    });
  }
}

export function syncExternalPluginSlots(plugins: PluginStatusDto[]) {
  for (const id of syncedIds) clearPluginSlots(id);
  const next = new Set<string>();
  for (const plugin of plugins) {
    if (plugin.kind !== 'external' || !plugin.enabled) continue;
    const ui = asUi(plugin.manifest?.ui);
    if (!ui?.slots?.length) continue;
    next.add(plugin.id);
    ui.slots.forEach((decl, index) => {
      if (decl && typeof decl.id === 'string' && EXTERNAL_SLOTS.has(decl.slot)) {
        registerExternalDecl(plugin, ui, decl, index);
      }
    });
  }
  syncedIds = next;
}
