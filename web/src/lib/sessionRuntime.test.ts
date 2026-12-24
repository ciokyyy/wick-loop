import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { BuildSummary, PluginStatusDto, Project, Session, SessionEvent, Settings } from '$lib/api/types';
import { pollBuilds } from '$lib/buildPoll';
import { playAlert } from '$lib/notify';
import { handlePluginsChanged, pluginStore } from '$lib/plugins/store.svelte';
import { sessionRuntime } from '$lib/sessionRuntime.svelte';

vi.mock('$lib/notify', () => ({
  playAlert: vi.fn(),
  registerWorker: vi.fn(async () => {}),
  reportVisible: vi.fn(),
  unlockSound: vi.fn()
}));

vi.mock('$lib/buildPoll', () => ({
  pollBuilds: vi.fn(() => vi.fn()),
  pollVisible: vi.fn(() => () => {})
}));

class FakeEventSource {
  static instances: FakeEventSource[] = [];
  url: string;
  onmessage: ((message: MessageEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  listeners = new Map<string, Array<(message: MessageEvent) => void>>();
  closed = false;
  constructor(url: string) {
    this.url = url;
    FakeEventSource.instances.push(this);
  }
  addEventListener(type: string, listener: (message: MessageEvent) => void) {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }
  emit(type: string, payload: unknown) {
    const event = { data: JSON.stringify(payload) } as MessageEvent;
    if (type === 'message') {
      this.onmessage?.(event);
      return;
    }
    for (const listener of this.listeners.get(type) ?? []) listener(event);
  }
  close() {
    this.closed = true;
  }
}

const makeProject = (id: string): Project => ({
  id,
  name: `Project ${id}`,
  root: `/tmp/${id}`,
  tools: []
});

const makeSession = (id: string, projectId = 'p1', parentId?: string): Session => ({
  id,
  projectId,
  title: `Session ${id}`,
  model: 'gemini-3.8-flash',
  thoughtLevel: '',
  parentId: parentId ?? null,
  createdAt: 1,
  updatedAt: 1
});

const makeEvent = (seq: number, sessionId: string, kind: SessionEvent['kind'], data: Record<string, unknown> = {}, at = 1000): SessionEvent => ({
  v: 1,
  seq,
  sessionId,
  kind,
  at,
  data
});

const defaultSettings: Settings = {
  title_generation: false,
  title_model: 'gemini-3.8-flash',
  default_model: 'gemini-3.8-flash',
  spec_reviewer: [],
  standards_reviewer: [],
  design_reviewer: [],
  subagent_tiers: { smol: [], mid: [], top: [] },
  goldfish_tiers: { smol: [], mid: [], top: [] },
  proxy_compression: false,
  ponytail_default_level: 'full',
  max_context_limit: 20,
  min_pressure_benefit_tokens: 0,
  emergency_threshold_percent: 25,
  preserve_recent_messages: 4,
  protected_tools: [],
  inject_tool: true,
  inject_nudge: true,
  tier2_trigger: 10,
  tier3_trigger: 20,
  base_url: '',
  allowed_roots: []
};

const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id,
  kind: 'builtin',
  enabled,
  devMode: false,
  active: enabled,
  state: enabled ? 'running' : 'disabled',
  generation: 0,
  error: null,
  manifest: null
});

beforeEach(() => {
  FakeEventSource.instances = [];
  vi.stubGlobal('EventSource', FakeEventSource);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => globalThis.setTimeout(() => cb(performance.now()), 0));
  vi.stubGlobal('cancelAnimationFrame', (id: number) => globalThis.clearTimeout(id));
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  sessionRuntime.reset();
});

afterEach(() => {
  sessionRuntime.reset();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('loadProjectSessions resets pagination, merges selected session, and drops stale responses', async () => {
  let resolveFirst!: (value: { sessions: Session[]; total: number; hasMore: boolean }) => void;
  const firstCall = new Promise<{ sessions: Session[]; total: number; hasMore: boolean }>((resolve) => {
    resolveFirst = resolve;
  });
  const sActive = makeSession('s-active', 'p2');
  sessionRuntime.selected = 's-active';
  sessionRuntime.selectedSession = sActive;

  const listSessionsPage = vi.spyOn(api, 'listSessionsPage')
    .mockReturnValueOnce(firstCall as never)
    .mockResolvedValueOnce({
      sessions: [makeSession('s2', 'p2'), makeSession('s2-child', 'p2', 's2')],
      total: 4,
      hasMore: true
    } as never);

  const p1Promise = sessionRuntime.loadProjectSessions('p1');
  const p2Promise = sessionRuntime.loadProjectSessions('p2');
  await p2Promise;

  resolveFirst({
    sessions: [makeSession('s1', 'p1')],
    total: 1,
    hasMore: false
  });
  await p1Promise;

  expect(listSessionsPage).toHaveBeenCalledTimes(2);
  expect(sessionRuntime.sessionsProjectId).toBe('p2');
  expect(sessionRuntime.sessions.map((s) => s.id)).toEqual(['s2', 's2-child', 's-active']);
  expect(sessionRuntime.sessionsHasMore).toBe(true);
  expect(sessionRuntime.sessionsTotal).toBe(4);
});

it('loadMoreSessions paginates using root count and ignores duplicate or exhausted calls', async () => {
  const listSessionsPage = vi.spyOn(api, 'listSessionsPage')
    .mockResolvedValueOnce({
      sessions: [makeSession('s1', 'p1'), makeSession('s1-sub', 'p1', 's1')],
      total: 3,
      hasMore: true
    } as never)
    .mockResolvedValueOnce({
      sessions: [makeSession('s2', 'p1')],
      total: 3,
      hasMore: false
    } as never);

  await sessionRuntime.loadProjectSessions('p1');
  await sessionRuntime.loadMoreSessions();

  expect(listSessionsPage).toHaveBeenNthCalledWith(2, {
    projectId: 'p1',
    limit: 10,
    offset: 1
  });
  expect(sessionRuntime.sessions.map((s) => s.id)).toEqual(['s1', 's1-sub', 's2']);
  expect(sessionRuntime.sessionsHasMore).toBe(false);

  await sessionRuntime.loadMoreSessions();
  expect(listSessionsPage).toHaveBeenCalledTimes(2);
});

it('handleSessionFilterChange resets offset and keeps activeOnly on the local query filter', async () => {
  const listSessionsPage = vi.spyOn(api, 'listSessionsPage').mockResolvedValue({
    sessions: [makeSession('s-match', 'p1')],
    total: 1,
    hasMore: false
  } as never);
  sessionRuntime.activeProjectId = 'p1';

  await sessionRuntime.handleSessionFilterChange({ q: 'match', activeOnly: true });

  expect(listSessionsPage).toHaveBeenCalledWith({
    projectId: 'p1',
    q: 'match',
    limit: 10,
    offset: 0
  });
  expect(sessionRuntime.sessionQueryFilter).toEqual({ q: 'match', activeOnly: true });
  expect(sessionRuntime.sessions.map((s) => s.id)).toEqual(['s-match']);
});

it('openStream batches SSE events, updates titles, reduces feed, applies snapshots, and retries on error', async () => {
  vi.useFakeTimers();
  vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
  vi.spyOn(api, 'listSessionsPage').mockResolvedValue({
    sessions: [makeSession('s1', 'p1'), makeSession('s-child', 'p1', 's1')],
    total: 2,
    hasMore: false
  } as never);

  sessionRuntime.selected = 's1';
  sessionRuntime.sessions = [makeSession('s1', 'p1')];
  sessionRuntime.openStream('s1');

  const stream = FakeEventSource.instances[0];
  expect(stream.url).toContain('/sessions/s1/events');

  const now = Date.now() + 10;
  stream.emit('message', makeEvent(1, 's1', 'session_title', { title: 'Renamed' }, now));
  stream.emit('message', makeEvent(2, 's1', 'prompt', { text: 'hello' }, now));
  await vi.runOnlyPendingTimersAsync();

  expect(sessionRuntime.sessions.find((s) => s.id === 's1')?.title).toBe('Renamed');
  expect(sessionRuntime.feed.items.some((item) => item.kind === 'user' && item.text === 'hello')).toBe(true);

  stream.emit('message', makeEvent(3, 's1', 'notice', { action: 'subagent_created' }, now));
  stream.emit('message', makeEvent(4, 's1', 'status', { state: 'idle' }, now));
  await vi.runOnlyPendingTimersAsync();

  expect(sessionRuntime.sessions.some((s) => s.id === 's-child')).toBe(true);
  expect(playAlert).toHaveBeenCalledWith(false);
  stream.emit('snapshot', { status: { state: 'working' }, usage: { used: 42, window: 100 } });
  expect(sessionRuntime.feed.status).toBe('working');
  expect(sessionRuntime.statuses.s1).toBe('working');

  stream.onerror?.();
  expect(stream.closed).toBe(true);
  await vi.advanceTimersByTimeAsync(1000);
  expect(FakeEventSource.instances).toHaveLength(2);
  expect(FakeEventSource.instances[1].url).toContain('after=4');
});

it('openStatusStream batches status updates, refreshes unknown sessions, and syncBuildPolling updates builds', async () => {
  vi.useFakeTimers();
  const listSessionsPage = vi.spyOn(api, 'listSessionsPage').mockResolvedValue({
    sessions: [makeSession('s1', 'p1'), makeSession('s-new', 'p1')],
    total: 2,
    hasMore: false
  } as never);
  vi.spyOn(api, 'listPlugins').mockResolvedValue([pluginEntry('plugin.spec', true)] as never);

  sessionRuntime.activeProjectId = 'p1';
  sessionRuntime.sessions = [makeSession('s1', 'p1')];
  sessionRuntime.openStatusStream();

  const stream = FakeEventSource.instances[0];
  stream.emit('status', { sessionId: 's-new', status: { state: 'working' } });
  await vi.runOnlyPendingTimersAsync();

  expect(sessionRuntime.statuses['s-new']).toBe('working');
  expect(listSessionsPage).toHaveBeenCalledTimes(1);

  stream.emit('plugins_changed', { pluginId: 'plugin.spec', generation: 2 });
  await vi.waitFor(() => expect(pluginStore.loaded).toBe(true));
  expect(pluginStore.generation).toBe(2);
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.spec', true)];
  const summary: BuildSummary = {
    projectId: 'p1',
    sessionId: 's1',
    spec: 'arch',
    building: true,
    ageMs: 100,
    total: 2,
    done: 1,
    parked: 0
  };
  let pushBuilds!: (next: Map<string, BuildSummary>) => void;
  vi.mocked(pollBuilds).mockImplementation((_fetch, onUpdate) => {
    pushBuilds = onUpdate;
    return vi.fn();
  });

  const stop = sessionRuntime.syncBuildPolling();
  pushBuilds(new Map([['s1', summary]]));
  expect(sessionRuntime.builds.get('s1')).toEqual(summary);
  expect(typeof stop).toBe('function');



  pluginStore.plugins = [pluginEntry('plugin.spec', false)];
  sessionRuntime.syncBuildPolling();
  expect(sessionRuntime.builds.size).toBe(0);
});

it('boot loads projects, models, settings, sessions, and redirects when wanted session is missing', async () => {
  vi.spyOn(api, 'listProjects').mockResolvedValue([makeProject('p1')] as never);
  vi.spyOn(api, 'listModels').mockResolvedValue([] as never);
  vi.spyOn(api, 'getSettings').mockResolvedValue(defaultSettings as never);
  vi.spyOn(api, 'listPlugins').mockResolvedValue([pluginEntry('plugin.spec', true)] as never);
  vi.spyOn(api, 'listSessionsPage').mockResolvedValue({
    sessions: [makeSession('s1', 'p1')],
    total: 1,
    hasMore: false
  } as never);
  const onRedirect = vi.fn();

  await sessionRuntime.boot({
    scope: 'p1',
    view: 'session',
    wantedSession: 'missing-id',
    onRedirect
  });

  expect(sessionRuntime.loading).toBe(false);
  expect(sessionRuntime.pluginsReady).toBe(true);
  expect(sessionRuntime.projects).toHaveLength(1);
  expect(sessionRuntime.sessions).toHaveLength(1);
  expect(onRedirect).toHaveBeenCalledWith('/p/p1/project/sessions');
});

it('loadEarlier pages to turn start, detects exhaustion, and ignores stale session changes', async () => {
  sessionRuntime.selected = 's1';
  sessionRuntime.log = [makeEvent(3, 's1', 'prompt', { text: 'current' })];
  const history = vi.spyOn(api, 'history')
    .mockResolvedValueOnce([
      makeEvent(1, 's1', 'prompt', { text: 'older' }),
      makeEvent(2, 's1', 'assistant_chunk', { text: 'reply' })
    ] as never)
    .mockResolvedValueOnce([] as never);

  await sessionRuntime.loadEarlier();

  expect(history).toHaveBeenCalledTimes(1);
  expect(history).toHaveBeenNthCalledWith(1, 's1', 3, { toTurnStart: true });
  expect(sessionRuntime.log.map((event) => event.seq)).toEqual([1, 2, 3]);
  expect(sessionRuntime.feed.items.some((item) => item.kind === 'user' && item.text === 'older')).toBe(true);
  expect(sessionRuntime.historyExhausted).toBe(false);

  sessionRuntime.log = [makeEvent(2, 's1', 'assistant_chunk', { text: 'tail' })];
  await sessionRuntime.loadEarlier();
  expect(sessionRuntime.historyExhausted).toBe(true);
  expect(sessionRuntime.hasMore).toBe(false);

  let rejectHistory!: (cause: Error) => void;
  history.mockReturnValueOnce(new Promise((_, reject) => { rejectHistory = reject; }) as never);
  sessionRuntime.syncSelectedStream('s1');
  sessionRuntime.log = [makeEvent(5, 's1', 'prompt', { text: 'latest' })];
  const pending = sessionRuntime.loadEarlier();
  sessionRuntime.selected = 's2';
  rejectHistory(new Error('stale failure'));
  await pending;
  expect(sessionRuntime.error).toBe('');
});

it('ensureSelectedSession fetches missing session, ignores stale responses, and retries after error', async () => {
  const s1 = makeSession('s1', 'p1');
  const missing = makeSession('s-missing', 'p1');
  let resolveSlow!: (value: { sessions: Session[]; total: number; hasMore: boolean }) => void;
  vi.spyOn(api, 'listProjects').mockResolvedValue([makeProject('p1')] as never);
  vi.spyOn(api, 'listModels').mockResolvedValue([] as never);
  vi.spyOn(api, 'getSettings').mockResolvedValue(defaultSettings as never);
  vi.spyOn(api, 'listPlugins').mockResolvedValue([] as never);
  const listSessionsPage = vi.spyOn(api, 'listSessionsPage')
    .mockResolvedValueOnce({ sessions: [s1], total: 1, hasMore: false } as never)
    .mockReturnValueOnce(new Promise((resolve) => { resolveSlow = resolve; }) as never)
    .mockRejectedValueOnce(new Error('temporary error'))
    .mockResolvedValueOnce({ sessions: [missing], total: 1, hasMore: false } as never);

  sessionRuntime.ensureSelectedSession('s-missing');
  expect(listSessionsPage).not.toHaveBeenCalled();

  await sessionRuntime.boot({ scope: 'p1', view: 'session', wantedSession: 's1' });
  sessionRuntime.selected = 's-missing';
  sessionRuntime.ensureSelectedSession('s-missing');
  sessionRuntime.selected = 's1';
  resolveSlow({ sessions: [missing], total: 1, hasMore: false });
  await Promise.resolve();
  await Promise.resolve();
  expect(sessionRuntime.selectedSession).toBeNull();

  sessionRuntime.selected = 's-missing';
  sessionRuntime.ensureSelectedSession('s-missing');
  await vi.waitFor(() => expect(sessionRuntime.error).toBe('temporary error'));
  sessionRuntime.error = '';

  sessionRuntime.ensureSelectedSession('s-missing');
  await vi.waitFor(() => expect(sessionRuntime.selectedSession?.id).toBe('s-missing'));
  expect(sessionRuntime.sessions.some((s) => s.id === 's-missing')).toBe(true);
});

it('closeStatusStream cancels queued frames and refreshSessions ignores stale errors', async () => {
  vi.useFakeTimers();
  sessionRuntime.openStatusStream();
  const stream = FakeEventSource.instances[0];
  stream.emit('status', { sessionId: 's-late', status: { state: 'working' } });
  sessionRuntime.closeStatusStream();
  await vi.runOnlyPendingTimersAsync();
  expect(sessionRuntime.statuses['s-late']).toBeUndefined();

  let rejectRefresh!: (cause: Error) => void;
  vi.spyOn(api, 'listSessionsPage')
    .mockReturnValueOnce(new Promise((_, reject) => { rejectRefresh = reject; }) as never)
    .mockResolvedValueOnce({ sessions: [makeSession('s2', 'p2')], total: 1, hasMore: false } as never);

  const staleRefresh = sessionRuntime.refreshSessions(true);
  await sessionRuntime.loadProjectSessions('p2');
  rejectRefresh(new Error('stale refresh'));
  await staleRefresh;
  expect(sessionRuntime.error).toBe('');
});

it('clears hydrating on closeStream and switching Sessions', () => {
  vi.spyOn(globalThis, 'requestAnimationFrame').mockImplementation(() => 1);
  vi.spyOn(globalThis, 'cancelAnimationFrame').mockImplementation(() => {});
  sessionRuntime.selected = 's1';
  sessionRuntime.openStream('s1');
  expect(sessionRuntime.hydrating).toBe(true);
  sessionRuntime.syncSelectedStream('s2');
  expect(sessionRuntime.hydrating).toBe(true);
  sessionRuntime.syncSelectedStream(null);
  expect(sessionRuntime.hydrating).toBe(false);
  sessionRuntime.selected = 's1';
  sessionRuntime.openStream('s1');
  sessionRuntime.closeStream();
  expect(sessionRuntime.hydrating).toBe(false);
});

it('keeps hydrating when the snapshot timer expires with no snapshot or pending events', async () => {
  vi.useFakeTimers();
  sessionRuntime.selected = 's1';
  sessionRuntime.openStream('s1');
  expect(sessionRuntime.hydrating).toBe(true);
  vi.advanceTimersByTime(1500);
  expect(sessionRuntime.hydrating).toBe(true);
  const stream = FakeEventSource.instances.at(-1)!;
  stream.emit('message', makeEvent(1, 's1', 'prompt', { text: 'Late event' }));
  await vi.runAllTimersAsync();
  expect(sessionRuntime.hydrating).toBe(false);
  expect(sessionRuntime.feed.items.some((item) => item.text === 'Late event')).toBe(true);
});
