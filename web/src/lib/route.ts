import { appPath, appSessionPath, appSettingsPath } from '$lib/apps/paths';

export { appPath, appSessionPath, appSettingsPath };
export type View = 'session' | 'new' | 'settings' | 'providers' | 'usage' | 'status' | 'plugins' | 'plugin' | 'prompts' | 'skills' | 'skill' | 'cache' | 'design' | 'spec' | 'project' | 'app' | 'appSession' | 'appSettings';

export type ProjectTab = 'sessions' | 'general' | 'rules' | 'mcp' | 'env' | 'secrets' | 'skills';

export const PROJECT_TABS: ProjectTab[] = ['sessions', 'general', 'rules', 'mcp', 'env', 'secrets', 'skills'];

export function viewDepth(view: View): number {
  if (view === 'skill' || view === 'cache' || view === 'spec' || view === 'plugin' || view === 'appSession' || view === 'appSettings') return 1;
  return 0;
}

export type Page = Exclude<View, 'session' | 'new' | 'cache' | 'skill' | 'spec' | 'project' | 'plugin' | 'app' | 'appSession' | 'appSettings'>;

export const sessionPath = (projectId: string, sessionId: string) => `/p/${projectId}/s/${sessionId}`;

export const cachePath = (projectId: string, sessionId: string) => `${sessionPath(projectId, sessionId)}/cache`;

export const specPath = (projectId: string, sessionId: string) => `${sessionPath(projectId, sessionId)}/spec`;

export const newPath = (projectId: string) => `/p/${projectId}/new`;

export const skillPath = (projectId: string, name: string) => `/p/${projectId}/skills/${name}`;

export const designPath = (projectId: string, sessionId?: string | null) =>
  sessionId ? `/p/${projectId}/design?session=${sessionId}` : `/p/${projectId}/design`;
export const pluginPath = (projectId: string | null, pluginId: string) =>
  projectId ? `/p/${projectId}/plugin/${pluginId}` : `/plugin/${pluginId}`;
export const viewPath = (projectId: string | null, view: Page) =>
  projectId ? `/p/${projectId}/${view}` : `/${view}`;

export const projectPath = (projectId: string, tab: ProjectTab) => `/p/${projectId}/project/${tab}`;


function decodeSegment(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function appRedirectPath(pluginId: string, projectId: string, pathname: string): string {
  const prefix = `/p/${projectId}`;
  const rest = pathname.startsWith(prefix) ? pathname.slice(prefix.length) : '';
  if (rest.startsWith('/s/')) return appSessionPath(pluginId, decodeSegment(rest.slice(3).split('/')[0] ?? ''));
  if (rest.startsWith('/project/')) {
    const tab = projectTabOf(rest.slice(9).split('/')[0] ?? '');
    return appSettingsPath(pluginId, tab === 'sessions' ? 'general' : tab);
  }
  return appPath(pluginId);
}

export function projectTabOf(tab: string | null | undefined): ProjectTab {
  return PROJECT_TABS.includes(tab as ProjectTab) ? (tab as ProjectTab) : 'sessions';
}

export function projectTabRedirect(projectId: string, view: View): string | null {
  if (view === 'skills') return projectPath(projectId, 'skills');
  return null;
}

export function viewOf(routeId: string | null | undefined): View {
  if (routeId?.endsWith('/apps/[pluginId]/settings/[tab]')) return 'appSettings';
  if (routeId?.endsWith('/apps/[pluginId]/s/[session]')) return 'appSession';
  if (routeId?.endsWith('/apps/[pluginId]')) return 'app';
  if (routeId?.endsWith('/new')) return 'new';
  if (routeId?.endsWith('/cache')) return 'cache';
  if (routeId?.endsWith('/project/[tab]')) return 'project';
  if (routeId?.endsWith('/spec')) return 'spec';
  if (routeId?.endsWith('/settings')) return 'settings';
  if (routeId?.endsWith('/prompts')) return 'prompts';
  if (routeId?.endsWith('/providers')) return 'providers';
  if (routeId?.endsWith('/usage')) return 'usage';
  if (routeId?.endsWith('/status')) return 'status';
  if (routeId?.endsWith('/plugin/[pluginId]')) return 'plugin';
  if (routeId?.endsWith('/plugins')) return 'plugins';
  if (routeId?.endsWith('/skills/[name]')) return 'skill';
  if (routeId?.endsWith('/skills')) return 'skills';
  if (routeId?.endsWith('/design')) return 'design';
  return 'session';
}

export function newSessionProjects<T extends { id: string }>(scope: string | null, projects: T[]): T[] {
  return scope ? projects.filter((project) => project.id === scope) : projects;
}

export function afterProjectDelete(remaining: { id: string }[]): string {
  const next = remaining[0];
  return next ? projectPath(next.id, 'sessions') : '/';
}

export function projectSwitchPath(
  id: string,
  sessions: { id: string; projectId: string; updatedAt: number }[],
  view: View,
  projectTab: ProjectTab
): string {
  if (view === 'project') return projectPath(id, projectTab);
  if (view === 'plugin') return `/p/${id}/plugins`;
  const latest = sessions.filter((s) => s.projectId === id).sort((a, b) => b.updatedAt - a.updatedAt)[0];
  if (latest) return sessionPath(id, latest.id);
  const page: Page =
    view === 'session' || view === 'new' || view === 'cache' || view === 'spec' || view === 'app' || view === 'appSession' || view === 'appSettings'
      ? 'settings'
      : view === 'skill'
        ? 'skills'
        : (view as Page);
  return viewPath(id, page);
}

export function missingSessionPath(
  sessions: { id: string; projectId: string; updatedAt: number }[],
  view: View,
  wanted: string | undefined
): string | null {
  if (view !== 'session' || sessions.some((s) => s.id === wanted)) return null;
  const fallback = [...sessions].sort((a, b) => b.updatedAt - a.updatedAt)[0];
  return fallback ? projectPath(fallback.projectId, 'sessions') : null;
}

export function afterSessionDeletePath(
  remaining: { id: string; projectId: string }[],
  deletedId: string,
  selectedId: string | null,
  projectId: string
): string | null {
  if (selectedId !== deletedId) return null;
  const next = remaining.find((item) => item.projectId === projectId) ?? remaining[0];
  return next ? sessionPath(next.projectId, next.id) : '/';
}

export function chosenDraftModel(models: { id: string }[], defaultModel: string): string {
  return models.some((entry) => entry.id === defaultModel) ? defaultModel : (models[0]?.id ?? '');
}
