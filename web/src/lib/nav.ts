import type { Project, Session } from '$lib/api/types';
import { resolveIcon, type CommandSlotItem, type SidebarNavItem, type TabSlotItem } from '$lib/plugins/types';
export { resolveIcon, type SidebarNavItem };
import { projectPath, sessionPath, specPath, viewPath, type Page } from '$lib/route';

export interface NavRuntime {
  readonly sidebarOpen: boolean;
  readonly pluginsReady: boolean;
  readonly current: Session | null;
  readonly activeProjectId: string | null;
  readonly activeProjectName: string;
  startSession: () => void;
  toggleSidebar: () => void;
  openView: (view: Page) => void;
  openCache: () => void;
  navigate: (href: string) => void;
  openDesign: () => void;
  openProjectSettings: () => void;
}

let runtime: NavRuntime | null = null;

export function setNavRuntime(next: NavRuntime | null) {
  runtime = next;
}

export function navRuntime(): NavRuntime | null {
  return runtime;
}

const sidebar: SidebarNavItem[] = [
  { id: 'core.sidebar.usage', pluginId: 'plugin.usage', order: 10, label: 'Usage', icon: 'chart-column', view: 'usage', href: (projectId) => viewPath(projectId, 'usage') },
  { id: 'core.sidebar.providers', pluginId: 'core', order: 20, label: 'Providers', icon: 'plug', view: 'providers', href: (projectId) => viewPath(projectId, 'providers') },
  { id: 'core.sidebar.status', pluginId: 'plugin.status', order: 30, label: 'Status', icon: 'activity', view: 'status', href: (projectId) => viewPath(projectId, 'status') },
  { id: 'core.sidebar.design', pluginId: 'plugin.craft', order: 40, label: 'Design', icon: 'sparkles', view: 'design', open: () => navRuntime()?.openDesign() },
  { id: 'core.sidebar.project', pluginId: 'core', order: 50, label: 'Project settings', icon: 'wrench', view: 'project', open: () => navRuntime()?.openProjectSettings() },
  { id: 'core.sidebar.settings', pluginId: 'core', order: 60, label: 'Settings', icon: 'settings', view: 'settings', href: (projectId) => viewPath(projectId, 'settings') }
];

const settingsTabs: TabSlotItem[] = [
  { id: 'core.settings.settings', pluginId: 'core', order: 10, tabId: 'settings', label: 'Preferences', href: viewPath(null, 'settings') },
  { id: 'core.settings.providers', pluginId: 'core', order: 20, tabId: 'providers', label: 'Providers', href: viewPath(null, 'providers') },
  { id: 'core.settings.usage', pluginId: 'plugin.usage', order: 30, tabId: 'usage', label: 'Usage', href: viewPath(null, 'usage') },
  { id: 'core.settings.status', pluginId: 'plugin.status', order: 40, tabId: 'status', label: 'Status', href: viewPath(null, 'status') },
  { id: 'core.settings.prompts', pluginId: 'core', order: 45, tabId: 'prompts', label: 'Prompts', href: viewPath(null, 'prompts') },
  { id: 'core.settings.plugins', pluginId: 'core', order: 50, tabId: 'plugins', label: 'Plugins', href: viewPath(null, 'plugins') }
];

const projectTabs: TabSlotItem[] = [
  { id: 'core.project.general', pluginId: 'core', order: 10, tabId: 'general', label: 'General' },
  { id: 'core.project.rules', pluginId: 'core', order: 20, tabId: 'rules', label: 'Rules' },
  { id: 'core.project.mcp', pluginId: 'core', order: 30, tabId: 'mcp', label: 'Tools' },
  { id: 'core.project.env', pluginId: 'core', order: 40, tabId: 'env', label: 'Env' },
  { id: 'core.project.secrets', pluginId: 'core', order: 45, tabId: 'secrets', label: 'Secrets', appOnly: true },
  { id: 'core.project.skills', pluginId: 'plugin.skills', order: 50, tabId: 'skills', label: 'Skills' }
];

const commands: CommandSlotItem[] = [
  {
    id: 'core.command.new', pluginId: 'core', order: 10, when: () => navRuntime() !== null,
    label: 'New session', group: 'Actions', icon: 'plus', run: () => navRuntime()?.startSession()
  },
  {
    id: 'core.command.sidebar', pluginId: 'core', order: 20, when: () => navRuntime() !== null,
    get label() { return navRuntime()?.sidebarOpen === false ? 'Show sidebar' : 'Hide sidebar'; },
    group: 'Actions', hint: '⌘B', icon: 'panel-left', run: () => navRuntime()?.toggleSidebar()
  },
  {
    id: 'core.command.reload', pluginId: 'core', order: 30, when: () => navRuntime() !== null,
    label: 'Reload app', group: 'Actions', hint: 'Refresh', icon: 'rotate-cw', run: () => window.location.reload()
  },
  {
    id: 'core.command.copy-link', pluginId: 'core', order: 40,
    when: () => { const rt = navRuntime(); return !!rt?.current; },
    label: 'Copy Session link', group: 'Actions', hint: 'Clipboard', icon: 'link',
    run: () => {
      const session = navRuntime()?.current;
      if (session) void navigator.clipboard?.writeText(`${location.origin}${sessionPath(session.projectId, session.id)}`);
    }
  },
  {
    id: 'core.command.spec', pluginId: 'plugin.spec', order: 50,
    when: () => { const rt = navRuntime(); return !!rt && rt.pluginsReady && !!rt.current; },
    label: 'Open Spec', group: 'Views', hint: 'Session', icon: 'file-text',
    run: () => {
      const session = navRuntime()?.current;
      if (session) navRuntime()?.navigate(specPath(session.projectId, session.id));
    }
  },
  {
    id: 'core.command.cache', pluginId: 'plugin.cache', order: 60,
    when: () => { const rt = navRuntime(); return !!rt && rt.pluginsReady && !!rt.current; },
    label: 'Open Cache', group: 'Views', hint: 'Session', icon: 'gauge', run: () => navRuntime()?.openCache()
  },
  {
    id: 'core.command.status', pluginId: 'plugin.status', order: 70,
    when: () => { const rt = navRuntime(); return !!rt && rt.pluginsReady; },
    label: 'Status', group: 'Views', icon: 'activity', run: () => navRuntime()?.openView('status')
  },
  {
    id: 'core.command.usage', pluginId: 'plugin.usage', order: 80,
    when: () => { const rt = navRuntime(); return !!rt && rt.pluginsReady; },
    label: 'Usage', group: 'Views', icon: 'chart-column', run: () => navRuntime()?.openView('usage')
  },
  {
    id: 'core.command.providers', pluginId: 'core', order: 90, when: () => navRuntime() !== null,
    label: 'Providers', group: 'Views', icon: 'plug', run: () => navRuntime()?.openView('providers')
  },
  {
    id: 'core.command.settings', pluginId: 'core', order: 100, when: () => navRuntime() !== null,
    label: 'Settings', group: 'Views', icon: 'settings', run: () => navRuntime()?.openView('settings')
  },
  {
    id: 'core.command.design', pluginId: 'plugin.craft', order: 110,
    when: () => { const rt = navRuntime(); return !!rt && rt.pluginsReady && !!rt.activeProjectId; },
    label: 'Design Canvas', group: 'Views',
    get hint() { return navRuntime()?.activeProjectName || undefined; },
    icon: 'sparkles', run: () => navRuntime()?.openDesign()
  },
  ...([
    ['general', 'Project general', 'sliders-horizontal'],
    ['rules', 'Project rules', 'scroll-text'],
    ['mcp', 'Tools', 'plug'],
    ['env', 'Environment', 'braces'],
    ['skills', 'Project Skills', 'sparkles']
  ] as const).map(([tab, label, icon], index): CommandSlotItem => ({
    id: `core.command.tab-${tab}`,
    pluginId: tab === 'skills' ? 'plugin.skills' : 'core',
    order: 120 + index * 10,
    when: () => {
      const rt = navRuntime();
      return !!rt && !!rt.activeProjectId && (tab !== 'skills' || rt.pluginsReady);
    },
    label,
    group: 'Project',
    get hint() { return navRuntime()?.activeProjectName || undefined; },
    icon: icon as CommandSlotItem['icon'],
    run: () => {
      const projectId = navRuntime()?.activeProjectId;
      if (projectId) navRuntime()?.navigate(projectPath(projectId, tab));
    }
  }))
];

export const builtinNav = { sidebar, settingsTabs, projectTabs, commands };

export function projectCommand(project: Project): CommandSlotItem {
  return {
    id: `core.command.project-${project.id}`,
    pluginId: 'core',
    order: 105,
    when: () => navRuntime() !== null,
    label: project.name,
    group: 'Projects',
    hint: project.root,
    icon: 'folder-closed',
    run: () => navRuntime()?.navigate(projectPath(project.id, 'general'))
  };
}
