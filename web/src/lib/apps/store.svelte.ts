import { api } from '$lib/api';
import type { PluginStatusDto, Project, Session, SessionStatus } from '$lib/api/types';

export const appsStore = $state({
  apps: [] as Project[],
  statuses: {} as Record<string, SessionStatus>,
  sessions: {} as Record<string, Session[]>,
  loading: false,
  loaded: false,
  error: null as string | null
});

let appsSeq = 0;

export async function refreshApps() {
  const seq = ++appsSeq;
  appsStore.loading = true;
  try {
    const list = await api.listApps();
    if (seq !== appsSeq) return;
    appsStore.apps = list;
    appsStore.loaded = true;
    appsStore.error = null;
  } catch (cause) {
    if (seq !== appsSeq) return;
    appsStore.loaded = true;
    appsStore.error = cause instanceof Error ? cause.message : String(cause);
  } finally {
    if (seq === appsSeq) appsStore.loading = false;
  }
}

export function pluginForApp(project: Project, plugins: PluginStatusDto[]): PluginStatusDto | undefined {
  return plugins.find((plugin) => plugin.appProjectId === project.id || plugin.id === project.appPluginId);
}

export function recordAppStatus(_projectId: string, sessionId: string, status: SessionStatus) {
  appsStore.statuses = { ...appsStore.statuses, [sessionId]: status };
}

const appSessionSeq = new Map<string, number>();
const appSessionLoads = new Map<string, Promise<void>>();

export function loadAppSessions(projectId: string): Promise<void> {
  const pending = appSessionLoads.get(projectId);
  if (pending) return pending;
  const seq = (appSessionSeq.get(projectId) ?? 0) + 1;
  appSessionSeq.set(projectId, seq);
  const job = api.listSessionsPage({ projectId, limit: 200 }).then((loaded) => {
    if (appSessionSeq.get(projectId) !== seq) return;
    appsStore.sessions = { ...appsStore.sessions, [projectId]: loaded.sessions };
  }).finally(() => {
    if (appSessionLoads.get(projectId) === job) appSessionLoads.delete(projectId);
  });
  appSessionLoads.set(projectId, job);
  return job;
}

export function addAppSession(projectId: string, session: Session) {
  const current = appsStore.sessions[projectId] ?? [];
  appsStore.sessions = {
    ...appsStore.sessions,
    [projectId]: [session, ...current.filter((item) => item.id !== session.id)]
  };
}

export function updateAppSession(projectId: string, session: Session) {
  const current = appsStore.sessions[projectId] ?? [];
  appsStore.sessions = {
    ...appsStore.sessions,
    [projectId]: current.map((item) => (item.id === session.id ? session : item))
  };
}
