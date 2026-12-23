import { api } from '$lib/api';
import type { PluginStatusDto, Project, SessionStatus } from '$lib/api/types';

export const appsStore = $state({
  apps: [] as Project[],
  statuses: {} as Record<string, SessionStatus>,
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

export function recordAppStatus(projectId: string, sessionId: string, status: SessionStatus) {
  appsStore.statuses = { ...appsStore.statuses, [sessionId]: status };
}
