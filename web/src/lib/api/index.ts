import { base, call, callWithHeaders, requestJson, sessionFileBase } from './client';
import type {
  BuildDetail,
  FoldResponse,
  McpServerRequest,
  PluginUpdateRequest,
  PromptFile,
  PromptImage,
  ProjectTool,
  RestoreBlockResponse,
  Session,
  SessionBlocks,
  SessionEvent,
  SessionFiles,
  Settings,
  DocSummaryDto,
  DocDto,
  CreateDocRequest,
  UpdateDocRequest,
  AttachDocRequest,
  AttachedDocDto,
  MoveDocRequest,
  TrackingRequest,
  ApplyIgnoreFixRequest,
  IgnoreFixPreview,
  IgnoreFixResult
} from './types';
export { sessionFileBase };

export const api = {
  listProjects: () => call('get', '/api/projects', {}),
  listApps: () => call('get', '/api/apps', {}),
  createProject: (name: string, root: string) =>
    call('post', '/api/projects', { json: { name, root } }),
  cloneProject: (repo: string, location: string) =>
    call('post', '/api/projects/clone', { json: { repo, location } }),
  updateProject: (
    id: string,
    patch: {
      name?: string;
      root?: string;
      tools?: ProjectTool[];
      defaultModel?: string | null;
      defaultReasoningEffort?: string | null;
    }
  ) => call('patch', '/api/projects/{id}', { path: { id }, json: patch }),
  deleteProject: (id: string) => call('delete', '/api/projects/{id}', { path: { id } }),
  getProjectDesign: (projectId: string) =>
    call('get', '/api/projects/{id}/design', { path: { id: projectId } }),
  getProjectRules: (projectId: string) =>
    call('get', '/api/projects/{id}/rules', { path: { id: projectId } }),
  putProjectRules: (projectId: string, text: string) =>
    call('put', '/api/projects/{id}/rules', { path: { id: projectId }, json: { text } }),
  getRules: () => call('get', '/api/rules', {}),
  putRules: (text: string) => call('put', '/api/rules', { json: { text } }),
  getProjectBuiltins: (projectId: string) =>
    call('get', '/api/projects/{id}/builtins', { path: { id: projectId } }),
  getProjectEnv: (projectId: string) =>
    call('get', '/api/projects/{id}/env', { path: { id: projectId } }),
  putProjectEnv: (projectId: string, set: Record<string, string>, remove: string[] = []) =>
    call('put', '/api/projects/{id}/env', { path: { id: projectId }, json: { set, remove } }),
  docs: (projectId: string): Promise<DocSummaryDto[]> =>
    call('get', '/api/projects/{id}/docs', { path: { id: projectId } }),
  doc: (projectId: string, path: string): Promise<DocDto> =>
    call('get', '/api/projects/{id}/docs/item', { path: { id: projectId }, query: { path } }),
  createDoc: (projectId: string, body: CreateDocRequest): Promise<DocDto> =>
    call('post', '/api/projects/{id}/docs', { path: { id: projectId }, json: body }),
  saveDoc: (projectId: string, body: UpdateDocRequest): Promise<DocDto> =>
    call('put', '/api/projects/{id}/docs/item', { path: { id: projectId }, json: body }),
  attachDocImage: (projectId: string, body: AttachDocRequest): Promise<AttachedDocDto> =>
    call('post', '/api/projects/{id}/docs/attachments', { path: { id: projectId }, json: body }),
  moveDoc: (projectId: string, body: MoveDocRequest): Promise<DocDto> =>
    call('post', '/api/projects/{id}/docs/move', { path: { id: projectId }, json: body }),
  setDocTracking: (projectId: string, body: TrackingRequest): Promise<DocDto> =>
    call('post', '/api/projects/{id}/docs/tracking', { path: { id: projectId }, json: body }),
  ignoreFixPreview: (projectId: string, path: string): Promise<IgnoreFixPreview> =>
    call('get', '/api/projects/{id}/docs/ignore-fix', { path: { id: projectId }, query: { path } }),
  applyIgnoreFix: (projectId: string, body: ApplyIgnoreFixRequest): Promise<IgnoreFixResult> =>
    call('post', '/api/projects/{id}/docs/ignore-fix', { path: { id: projectId }, json: body }),
  listFolders: (path?: string, hidden?: boolean) =>
    call('get', '/api/fs', { query: { path, hidden: hidden ? 1 : undefined } }),
  makeFolder: (parent: string, name: string) =>
    call('post', '/api/fs/mkdir', { json: { parent, name } }),
  listMcpServers: (projectId: string) =>
    call('get', '/api/mcp/servers', { query: { project: projectId } }),
  addMcpServer: (server: McpServerRequest) => call('post', '/api/mcp/servers', { json: server }),
  updateMcpServer: (name: string, server: McpServerRequest) =>
    call('patch', '/api/mcp/servers/{name}', { path: { name }, json: server }),
  removeMcpServer: (name: string) => call('delete', '/api/mcp/servers/{name}', { path: { name } }),
  testMcpServer: (server: McpServerRequest) =>
    call('post', '/api/mcp/servers/test', { json: server }),
  mcpLogin: (name: string) => call('post', '/api/mcp/servers/{name}/login', { path: { name } }),
  mcpLogout: (name: string) => call('delete', '/api/mcp/servers/{name}/login', { path: { name } }),

  listSessions: (projectId?: string) => call('get', '/api/sessions', { query: { projectId } }),
  listSessionsPage: async (query?: {
    projectId?: string;
    limit?: number;
    offset?: number;
    q?: string;
    sinceMs?: number;
    activeOnly?: boolean;
  }): Promise<{ sessions: Session[]; total: number; hasMore: boolean }> => {
    const { data, headers } = await callWithHeaders('get', '/api/sessions', { query });
    const sessions = data ?? [];
    const rawTotal = headers.get('x-total-count');
    const parsed = rawTotal !== null && rawTotal.trim() !== '' ? Number(rawTotal) : Number.NaN;
    const total = Number.isFinite(parsed) ? parsed : sessions.filter((s) => !s.parentId).length;
    return { sessions, total, hasMore: headers.get('x-has-more') === 'true' };
  },
  createSession: (
    projectId: string,
    title: string | undefined,
    model?: string,
    thoughtLevel?: string
  ) => call('post', '/api/sessions', { json: { projectId, title, model, thoughtLevel } }),
  updateSession: (id: string, patch: { title?: string; model?: string; thoughtLevel?: string }) =>
    call('patch', '/api/sessions/{id}', { path: { id }, json: patch }),
  deleteSession: (id: string) => call('delete', '/api/sessions/{id}', { path: { id } }),
  sessionFiles: (id: string, source = 'session') =>
    call('get', '/api/sessions/{id}/files', { path: { id }, query: { source } }) as Promise<SessionFiles>,
  sessionBlocks: (id: string) =>
    call('get', '/api/sessions/{id}/blocks', { path: { id } }) as Promise<SessionBlocks>,
  restoreBlock: (id: string, blockId: string) =>
    call('post', '/api/sessions/{id}/blocks/{block_id}/restore', {
      path: { id, block_id: blockId }
    }) as Promise<RestoreBlockResponse>,
  foldSession: (id: string) =>
    call('post', '/api/sessions/{id}/fold', { path: { id } }) as Promise<FoldResponse>,
  builds: () => call('get', '/api/builds', {}),
  sessionBuild: (id: string) =>
    call('get', '/api/sessions/{id}/build', { path: { id } }) as Promise<BuildDetail>,
  prompt: (id: string, text: string, images: PromptImage[], files: PromptFile[] = [], options?: { async?: boolean; voice?: boolean }) =>
    call('post', '/api/sessions/{id}/prompt', {
      path: { id },
      ...(options?.async ? { query: { async: true } } : {}),
      json: { text, images, files, ...(options?.voice ? { voice: true } : {}) }
    }),
  steer: (id: string, text: string, images: PromptImage[], files: PromptFile[] = [], voice = false) =>
    call('post', '/api/sessions/{id}/steer', { path: { id }, json: { text, images, files, ...(voice ? { voice: true } : {}) } }),
  cancel: (id: string) => call('post', '/api/sessions/{id}/cancel', { path: { id } }),

  listModels: () => call('get', '/api/models', {}),
  refreshModels: () => call('post', '/api/models/refresh', {}),

  listToolKeys: () => call('get', '/api/tool-keys', {}),
  transcribe: (audio: Blob) =>
    call('post', '/api/transcribe', {
      headers: { 'content-type': audio.type || 'audio/webm' },
      body: audio
    }),
  setToolKey: (name: string, value: string) =>
    call('put', '/api/tool-keys/{name}', { path: { name }, json: { value } }),

  getSettings: () => call('get', '/api/settings', {}),
  listCraft: () => call('get', '/api/craft', {}),
  updateSettings: (settings: Settings) => call('put', '/api/settings', { json: settings }),

  providerUsage: (provider: string, refresh = false) =>
    call('get', '/api/providers/{provider}/usage', { path: { provider }, query: { refresh } }),
  listSkills: (projectId?: string | null, q?: string, limit?: number) =>
    call('get', '/api/skills', { query: { project: projectId ?? undefined, q, limit } }),
  skillDetail: (name: string) => call('get', '/api/skills/{name}', { path: { name } }),
  skillHistory: (name: string) => call('get', '/api/skills/{name}/history', { path: { name } }),
  sessionUsage: (id: string, limit?: number) =>
    call('get', '/api/sessions/{id}/usage', { path: { id }, query: { limit } }),
  listProviders: () => call('get', '/api/providers', {}),
  startAgyLogin: (label: string) =>
    call('post', '/api/providers/agy/login', { json: { label } }),
  getAgyLogin: (id: string) => call('get', '/api/providers/agy/login/{id}', { path: { id } }),
  cancelAgyLogin: (id: string) => call('delete', '/api/providers/agy/login/{id}', { path: { id } }),
  completeAgyLogin: (id: string, address: string) =>
    call('post', '/api/providers/agy/login/{id}/complete', { path: { id }, json: { address } }),
  signOutAccount: (id: string) =>
    call('delete', '/api/providers/agy/accounts/{id}', { path: { id } }),
  setProviderKey: (id: string, key: string) =>
    call('put', '/api/providers/{id}/key', { path: { id }, json: { key } }),
  startCodexLogin: (label = '') =>
    call('post', '/api/providers/openai-codex/login', { json: { label } }),
  getCodexLogin: (id: string) =>
    call('get', '/api/providers/openai-codex/login/{id}', { path: { id } }),
  startClaudeLogin: (label = '') =>
    call('post', '/api/providers/claude/login', { json: { label } }),
  getClaudeLogin: (id: string) =>
    call('get', '/api/providers/claude/login/{id}', { path: { id } }),
  cancelClaudeLogin: (id: string) =>
    call('delete', '/api/providers/claude/login/{id}', { path: { id } }),
  completeClaudeLogin: (id: string, code: string) =>
    call('post', '/api/providers/claude/login/{id}/complete', { path: { id }, json: { code } }),
  cancelCodexLogin: (id: string) =>
    call('delete', '/api/providers/openai-codex/login/{id}', { path: { id } }),
  listPrompts: () => call('get', '/api/prompts', {}),
  getPrompt: (id: string) => call('get', '/api/prompts/{id}', { path: { id } }),
  updatePrompt: (id: string, text: string) =>
    call('put', '/api/prompts/{id}', { path: { id }, json: { text } }),
  deletePrompt: (id: string) => call('delete', '/api/prompts/{id}', { path: { id } }),
  listPlugins: () => call('get', '/api/plugins', {}),
  updatePlugin: (id: string, patch: PluginUpdateRequest) =>
    call('put', '/api/plugins/{id}', { path: { id }, json: patch }),
  reloadPlugin: (id: string) => call('post', '/api/plugins/{id}/reload', { path: { id } }),
  getPluginLogs: (id: string) => call('get', '/api/plugins/{id}/logs', { path: { id } }),
  getPluginSecrets: (id: string) => call('get', '/api/plugins/{id}/secrets', { path: { id } }),
  putPluginSecrets: (id: string, set: Record<string, string>, remove: string[] = []) =>
    call('put', '/api/plugins/{id}/secrets', { path: { id }, json: { set, remove } }),
  addExternalPlugin: (path: string) => call('post', '/api/plugins/external', { json: { path } }),
  removeExternalPlugin: (id: string, confirm = false) =>
    call('delete', '/api/plugins/external/{id}', { path: { id }, query: confirm ? { confirm: true } : undefined }),
  history: (
    id: string,
    before: number,
    options: { limit?: number; toTurnStart?: boolean } = {}
  ) => {
    const params = new URLSearchParams({ before: String(before) });
    if (options.toTurnStart) {
      params.set('toTurnStart', 'true');
    } else {
      params.set('limit', String(options.limit ?? 8));
    }
    return requestJson<SessionEvent[]>(
      `/api/sessions/${encodeURIComponent(id)}/history?${params.toString()}`
    );
  },
  systemStatus: (refresh = false) =>
    call('get', '/api/status/system', { query: refresh ? { refresh } : undefined }),
  binariesStatus: (refresh = false) =>
    call('get', '/api/status/binaries', { query: refresh ? { refresh } : undefined }),
  tokenStatus: (month?: string) => call('get', '/api/status/tokens', { query: { month } }),

  pushKey: () => call('get', '/api/push/key', {}),
  pushSubscribe: (subscription: { endpoint: string; p256dh: string; auth: string }) =>
    call('post', '/api/push/subscribe', { json: subscription }),
  pushUnsubscribe: (endpoint: { endpoint: string }) =>
    call('post', '/api/push/unsubscribe', { json: endpoint }),
  pushTest: () => call('post', '/api/push/test', {}),
  pushVisible: (sessionId: string) => call('post', '/api/push/visible', { json: { sessionId } })
};

export function eventsUrl(sessionId: string, after = 0, limit = 0): string {
  const window = limit > 0 ? `&limit=${limit}` : '';
  return `${base}/api/sessions/${encodeURIComponent(sessionId)}/events?after=${after}${window}`;
}

export function statusEventsUrl(): string {
  return `${base}/api/status/sessions/events`;
}
