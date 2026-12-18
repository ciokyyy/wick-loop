import type { PluginStatusDto } from '$lib/api/types';
import IssuesPanel from '$lib/components/IssuesPanel.svelte';
import { pluginPath } from '$lib/route';
import { clearPluginSlots, registerSlotItem } from './slots.svelte';
import {
  parsePanelPercent,
  type ActionSlotItem,
  type IconName,
  type RightPanelItem,
  type SidebarNavItem,
  type TabSlotItem
} from './types';

const sidebar: SidebarNavItem[] = [
  { id: 'core.sidebar.usage', pluginId: 'plugin.usage', order: 10, label: 'Usage', icon: 'chart-column', view: 'usage' },
  { id: 'core.sidebar.providers', pluginId: 'core', order: 20, label: 'Providers', icon: 'plug', view: 'providers' },
  { id: 'core.sidebar.status', pluginId: 'plugin.status', order: 30, label: 'Status', icon: 'activity', view: 'status' },
  { id: 'core.sidebar.design', pluginId: 'plugin.design', order: 40, label: 'Design', icon: 'sparkles', view: 'design' },
  { id: 'core.sidebar.project', pluginId: 'core', order: 50, label: 'Project settings', icon: 'wrench', view: 'project' },
  { id: 'core.sidebar.settings', pluginId: 'core', order: 60, label: 'Settings', icon: 'settings', view: 'settings' }
];

const settingsTabs: TabSlotItem[] = [
  { id: 'core.settings.settings', pluginId: 'core', order: 10, tabId: 'settings', label: 'Preferences', href: '/settings' },
  { id: 'core.settings.providers', pluginId: 'core', order: 20, tabId: 'providers', label: 'Providers', href: '/providers' },
  { id: 'core.settings.usage', pluginId: 'plugin.usage', order: 30, tabId: 'usage', label: 'Usage', href: '/usage' },
  { id: 'core.settings.status', pluginId: 'plugin.status', order: 40, tabId: 'status', label: 'Status', href: '/status' },
  { id: 'core.settings.prompts', pluginId: 'core', order: 45, tabId: 'prompts', label: 'Prompts', href: '/prompts' },
  { id: 'core.settings.plugins', pluginId: 'core', order: 50, tabId: 'plugins', label: 'Plugins', href: '/plugins' }
];

const projectTabs: TabSlotItem[] = [
  { id: 'core.project.general', pluginId: 'core', order: 10, tabId: 'general', label: 'General' },
  { id: 'core.project.rules', pluginId: 'core', order: 20, tabId: 'rules', label: 'Rules' },
  { id: 'core.project.mcp', pluginId: 'core', order: 30, tabId: 'mcp', label: 'MCP tools' },
  { id: 'core.project.env', pluginId: 'core', order: 40, tabId: 'env', label: 'Env' },
  { id: 'core.project.skills', pluginId: 'plugin.skills', order: 50, tabId: 'skills', label: 'Skills' }
];

for (const item of sidebar) registerSlotItem('sidebar.nav', item);
for (const item of settingsTabs) registerSlotItem('settings.tabs', item);
for (const item of projectTabs) registerSlotItem('project.tabs', item);
registerSlotItem('session.rightPanel', {
  id: 'issues',
  pluginId: 'core',
  order: 200,
  title: 'Issues',
  icon: 'file-text',
  component: IssuesPanel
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
