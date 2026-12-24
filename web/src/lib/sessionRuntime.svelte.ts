import { tick } from 'svelte';
import { api, eventsUrl, statusEventsUrl } from '$lib/api';
import type {
  BuildSummary,
  Model,
  Project,
  Session,
  SessionEvent,
  SessionStatus,
  Settings as SettingsDto
} from '$lib/api/types';
import { pollBuilds } from '$lib/buildPoll';
import { applyEvent, applySnapshot, emptyFeedState, statusOf, type FeedState } from '$lib/feed';
import { playAlert } from '$lib/notify';
import { handlePluginsChanged, pluginStore, refreshPlugins } from '$lib/plugins/store.svelte';
import { appsStore, recordAppStatus } from '$lib/apps/store.svelte';
import { missingSessionPath, type View } from '$lib/route';

interface SessionQueryFilter {
  q: string;
  sinceMs?: number;
  activeOnly?: boolean;
}

interface BootOptions {
  scope?: string | null;
  lastProject?: string | null;
  view: View;
  wantedSession?: string | null;
  onRedirect?: (path: string) => void | Promise<void>;
}

const PAGE = 8;
const SESSION_PAGE_SIZE = 10;

function defaultSettings(): SettingsDto {
  return {
    title_generation: true,
    title_model: 'openrouter/openrouter/free',
    default_model: 'gemini-3.8-flash',
    spec_reviewer: [{ model: 'gemini-3.8-flash', reasoning_effort: null }],
    standards_reviewer: [{ model: 'gemini-3.8-flash', reasoning_effort: null }],
    design_reviewer: [{ model: 'gemini-4-hydrogen', reasoning_effort: 'high' }],
    subagent_tiers: {
      smol: [{ model: 'gemini-3.8-flash', reasoning_effort: null }],
      mid: [{ model: 'gemini-3.8-flash', reasoning_effort: null }],
      top: [{ model: 'gemini-3.8-flash', reasoning_effort: null }]
    },
    goldfish_tiers: { smol: [], mid: [], top: [] },
    proxy_compression: true,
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
}

let projects = $state<Project[]>([]);
let sessions = $state<Session[]>([]);
let models = $state<Model[]>([]);
let settings = $state<SettingsDto>(defaultSettings());
let log = $state<SessionEvent[]>([]);
let feed = $state<FeedState>(emptyFeedState());
let loadingMore = $state(false);
let historyExhausted = $state(false);
let statuses = $state<Record<string, SessionStatus>>({});
let builds = $state<Map<string, BuildSummary>>(new Map());
let loading = $state(true);
let pluginsReady = $state(false);
let error = $state('');
let sessionQueryFilter = $state<SessionQueryFilter>({ q: '' });
let sessionsHasMore = $state(false);
let sessionsTotal = $state(0);
let sessionsLoadingMore = $state(false);
let sessionsRootOffset = $state(0);
let sessionsProjectId = $state<string | null>(null);
let selectedSession = $state<Session | null>(null);
let projectSessionCount = $state(0);
let selected = $state<string | null>(null);
let activeProjectId = $state<string | null>(null);
let inFlightSends = $state(0);
let hydrating = $state(false);

const selectedLookup = new Set<string>();
let source: EventSource | null = null;
let statusSource: EventSource | null = null;
let statusFrame: number | null = null;
let statusQueued: Record<string, SessionStatus> = {};
let sessionsRefreshedAt = 0;
let sessionRequestToken = 0;
let projectCountToken = 0;
let bootToken = 0;
let retry: ReturnType<typeof setTimeout> | null = null;
let frame: number | null = null;
let flush: (() => void) | null = null;
let awaitingSnapshot = false;
let hydrationTimer: ReturnType<typeof setTimeout> | null = null;
let hydrationToken = 0;

function clearHydrationTimer() {
  if (hydrationTimer !== null) clearTimeout(hydrationTimer);
  hydrationTimer = null;
}

function releaseHydration(token: number) {
  void tick().then(() => {
    if (token === hydrationToken) hydrating = false;
  });
}

function fail(cause: unknown) {
  error = cause instanceof Error ? cause.message : String(cause);
}

function rootCount(list: Session[]) {
  return list.filter((session) => !session.parentId).length;
}

function mergeSessions(existing: Session[], incoming: Session[]): Session[] {
  if (incoming.length === 0) return existing;
  const byId = new Map(existing.map((session) => [session.id, session]));
  for (const session of incoming) byId.set(session.id, session);
  const merged: Session[] = [];
  const seen = new Set<string>();
  for (const session of existing) {
    const next = byId.get(session.id);
    if (next && !seen.has(next.id)) {
      merged.push(next);
      seen.add(next.id);
    }
  }
  for (const session of incoming) {
    if (!seen.has(session.id)) {
      merged.push(session);
      seen.add(session.id);
    }
  }
  return merged;
}

function sessionPageQuery(
  filter: SessionQueryFilter,
  limit: number,
  offset: number,
  projectId: string | null | undefined = activeProjectId ?? sessionsProjectId
) {
  return {
    ...(projectId ? { projectId } : {}),
    ...(filter.q ? { q: filter.q } : {}),
    ...(filter.sinceMs !== undefined ? { sinceMs: filter.sinceMs } : {}),
    ...(filter.activeOnly !== undefined ? { activeOnly: filter.activeOnly } : {}),
    limit,
    offset
  };
}

function closeStream() {
  hydrationToken += 1;
  clearHydrationTimer();
  awaitingSnapshot = false;
  hydrating = false;
  if (retry) clearTimeout(retry);
  retry = null;
  if (frame !== null) cancelAnimationFrame(frame);
  frame = null;
  flush?.();
  flush = null;
  source?.close();
  source = null;
}

function closeStatusStream() {
  if (statusFrame !== null) cancelAnimationFrame(statusFrame);
  statusFrame = null;
  statusQueued = {};
  statusSource?.close();
  statusSource = null;
}

function flushVisible() {
  if (document.visibilityState === 'visible') flush?.();
}

function reset() {
  closeStream();
  closeStatusStream();
  bootToken += 1;
  sessionRequestToken += 1;
  projectCountToken += 1;
  selectedLookup.clear();
  sessionsRefreshedAt = 0;
  projects = [];
  sessions = [];
  models = [];
  settings = defaultSettings();
  log = [];
  feed = emptyFeedState();
  loadingMore = false;
  historyExhausted = false;
  statuses = {};
  builds = new Map();
  loading = true;
  pluginsReady = false;
  error = '';
  sessionQueryFilter = { q: '' };
  sessionsHasMore = false;
  sessionsTotal = 0;
  sessionsLoadingMore = false;
  sessionsRootOffset = 0;
  sessionsProjectId = null;
  selectedSession = null;
  projectSessionCount = 0;
  selected = null;
  activeProjectId = null;
  inFlightSends = 0;
}

async function lookupWantedSession(wanted: string, token: number) {
  const lookup = await api.listSessionsPage({ q: wanted, limit: 1 });
  if (token !== bootToken) return;
  const found = lookup.sessions.find((session) => session.id === wanted) ?? null;
  if (!found) return;
  selectedLookup.add(wanted);
  selectedSession = found;
  sessions = mergeSessions(sessions, [found]);
}

function pickBootProject(loadedProjects: Project[], options: BootOptions): Project | null {
  const scoped = options.scope ? loadedProjects.find((project) => project.id === options.scope) : undefined;
  const remembered = options.lastProject ? loadedProjects.find((project) => project.id === options.lastProject) : undefined;
  return scoped ?? remembered ?? loadedProjects[0] ?? null;
}

function isAppProject(projectId: string | null | undefined): boolean {
  return Boolean(projectId && (appsStore.apps.some((app) => app.id === projectId) || pluginStore.plugins.some((plugin) => plugin.appProjectId === projectId)));
}

async function resolveBootSession(options: BootOptions, token: number) {
  if (isAppProject(options.scope)) return;
  const wanted = options.wantedSession;
  if (options.view === 'session' && wanted && !sessions.some((session) => session.id === wanted)) {
    await lookupWantedSession(wanted, token);
    if (token !== bootToken) return;
  }
  const redir = missingSessionPath(sessions, options.view, wanted ?? undefined);
  if (redir) await options.onRedirect?.(redir);
}

async function boot(options: BootOptions) {
  const token = ++bootToken;
  try {
    const [loadedProjects, loadedModels, loadedSettings] = await Promise.all([
      api.listProjects(),
      api.listModels(),
      api.getSettings(),
      refreshPlugins().finally(() => {
        if (token === bootToken) pluginsReady = true;
      })
    ]);
    if (token !== bootToken) return;
    const project = pickBootProject(loadedProjects, options);
    const projectId = project?.id ?? null;
    const loadedPage = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, 0, projectId));
    if (token !== bootToken) return;
    projects = loadedProjects;
    sessions = loadedPage.sessions;
    sessionsHasMore = loadedPage.hasMore;
    sessionsTotal = loadedPage.total;
    sessionsRootOffset = rootCount(loadedPage.sessions);
    sessionsProjectId = projectId;
    activeProjectId = projectId;
    models = loadedModels;
    settings = loadedSettings;
    await resolveBootSession(options, token);
  } catch (cause) {
    if (token === bootToken) fail(cause);
  } finally {
    if (token === bootToken) loading = false;
  }
}

function openStatusStream() {
  closeStatusStream();
  const stream = new EventSource(statusEventsUrl());
  const apply = () => {
    statusFrame = null;
    if (!statusSource) return;
    const batch = statusQueued;
    statusQueued = {};
    const changed = Object.entries(batch).filter(([id, state]) => statuses[id] !== state);
    if (changed.length > 0) statuses = { ...statuses, ...Object.fromEntries(changed) };
    const known = new Set(sessions.map((session) => session.id));
    if (Object.keys(batch).some((id) => !known.has(id))) void refreshSessions();
  };
  stream.addEventListener('status', (message) => {
    try {
      const payload = JSON.parse((message as MessageEvent).data) as {
        sessionId: string;
        projectId?: string;
        status?: { state?: unknown };
      };
      const state = statusOf(payload.status?.state);
      if (payload.projectId && isAppProject(payload.projectId)) {
        recordAppStatus(payload.projectId, payload.sessionId, state);
        return;
      }
      statusQueued[payload.sessionId] = state;
      if (statusFrame === null) statusFrame = requestAnimationFrame(apply);
    } catch (cause) {
      console.warn('Invalid status event', cause);
    }
  });
  stream.addEventListener('plugins_changed', (message) => {
    try {
      const payload = JSON.parse((message as MessageEvent).data) as { pluginId?: string; generation?: number };
      void handlePluginsChanged(payload);
    } catch (cause) {
      console.warn('Invalid plugins_changed event', cause);
    }
  });
  statusSource = stream;
}

function syncBuildPolling() {
  if (!pluginStore.loaded || !pluginStore.isEnabled('plugin.spec')) {
    builds = new Map();
    return;
  }
  return pollBuilds(api.builds, (next) => (builds = next));
}

async function loadProjectSessions(projectId: string) {
  const token = ++sessionRequestToken;
  sessionsProjectId = projectId;
  sessionsRootOffset = 0;
  sessionsHasMore = false;
  sessionsTotal = 0;
  sessionsLoadingMore = false;
  sessions = [];
  try {
    const loadedPage = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, 0, projectId));
    if (token !== sessionRequestToken) return;
    const active = selectedSession?.id === selected ? selectedSession : null;
    sessions = mergeSessions(loadedPage.sessions, active && active.projectId === projectId ? [active] : []);
    sessionsRootOffset = rootCount(loadedPage.sessions);
    sessionsHasMore = loadedPage.hasMore;
    sessionsTotal = loadedPage.total;
  } catch (cause) {
    if (token === sessionRequestToken) fail(cause);
  }
}

async function refreshSessions(force = false) {
  if (!force && Date.now() - sessionsRefreshedAt < 5000) return;
  sessionsRefreshedAt = Date.now();
  const token = sessionRequestToken;
  const limit = Math.min(200, Math.max(SESSION_PAGE_SIZE, sessionsRootOffset || SESSION_PAGE_SIZE));
  try {
    const loadedPage = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, limit, 0));
    if (token !== sessionRequestToken) return;
    sessions = mergeSessions(sessions, loadedPage.sessions);
    sessionsTotal = loadedPage.total;
    sessionsHasMore = loadedPage.hasMore;
  } catch (cause) {
    if (token === sessionRequestToken) fail(cause);
  }
}

async function handleSessionFilterChange(next: SessionQueryFilter) {
  sessionRequestToken += 1;
  const token = sessionRequestToken;
  sessionQueryFilter = { ...next };
  sessionsLoadingMore = false;
  try {
    const loadedPage = await api.listSessionsPage(sessionPageQuery(next, SESSION_PAGE_SIZE, 0));
    if (token !== sessionRequestToken) return;
    sessions = mergeSessions([], loadedPage.sessions);
    sessionsRootOffset = rootCount(loadedPage.sessions);
    sessionsHasMore = loadedPage.hasMore;
    sessionsTotal = loadedPage.total;
  } catch (cause) {
    if (token === sessionRequestToken) fail(cause);
  }
}

async function loadMoreSessions() {
  if (!sessionsHasMore || sessionsLoadingMore) return;
  const token = sessionRequestToken;
  sessionsLoadingMore = true;
  try {
    const loadedPage = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, sessionsRootOffset));
    if (token !== sessionRequestToken) return;
    sessions = mergeSessions(sessions, loadedPage.sessions);
    sessionsRootOffset += rootCount(loadedPage.sessions);
    sessionsHasMore = loadedPage.hasMore;
    sessionsTotal = loadedPage.total;
  } catch (cause) {
    if (token === sessionRequestToken) fail(cause);
  } finally {
    if (token === sessionRequestToken) sessionsLoadingMore = false;
  }
}

function applyStreamBatch(id: string, batch: SessionEvent[], openedAt: number) {
  for (const event of batch) {
    if (event.kind === 'session_title' && typeof event.data.title === 'string') {
      sessions = sessions.map((session) => session.id === id ? { ...session, title: event.data.title as string } : session);
    }
  }
  if (batch.some((event) => event.kind === 'notice' && event.data.action === 'subagent_created')) {
    void refreshSessions(true);
  }
  log = [...log, ...batch];
  const finished = batch.find(
    (event) => event.at >= openedAt && (event.kind === 'error' || (event.kind === 'status' && event.data.state === 'idle'))
  );
  if (finished && document.visibilityState === 'visible') playAlert(finished.kind === 'error');
  feed = batch.reduce(applyEvent, feed);
}

function openStream(id: string, startAfter = 0) {
  if (selected !== id) return;
  closeStream();
  const hydrate = startAfter === 0;
  const token = hydrationToken;
  awaitingSnapshot = hydrate;
  hydrating = hydrate;
  let after = startAfter;
  const openedAt = Date.now();
  let pending: SessionEvent[] = [];
  const apply = () => {
    frame = null;
    flush = null;
    if (selected !== id || pending.length === 0) {
      pending = [];
      return;
    }
    const batch = pending;
    pending = [];
    applyStreamBatch(id, batch, openedAt);
  };
  const schedule = () => {
    if (flush) return;
    flush = () => {
      if (frame !== null) cancelAnimationFrame(frame);
      apply();
    };
    frame = requestAnimationFrame(flush);
  };
  if (hydrate) {
    hydrationTimer = setTimeout(() => {
      if (token !== hydrationToken || selected !== id) return;
      hydrationTimer = null;
      awaitingSnapshot = false;
      if (pending.length > 0) {
        apply();
        releaseHydration(token);
      }
    }, 1500);
  }
  const stream = new EventSource(eventsUrl(id, after, after === 0 ? PAGE : 0));
  stream.onmessage = (message) => {
    try {
      const event = JSON.parse(message.data) as SessionEvent;
      if (event.sessionId !== id) return;
      pending.push(event);
      after = Math.max(after, event.seq);
      if (!awaitingSnapshot && hydrating && token === hydrationToken) {
        apply();
        releaseHydration(token);
      } else if (!awaitingSnapshot) schedule();
    } catch (cause) {
      console.warn('Invalid session event', cause);
    }
  };
  stream.addEventListener('snapshot', (message) => {
    const settling = awaitingSnapshot;
    if (settling) {
      awaitingSnapshot = false;
      clearHydrationTimer();
    }
    if (selected !== id) return;
    apply();
    if (settling || (hydrating && token === hydrationToken)) releaseHydration(token);
    try {
      let next = applySnapshot(feed, JSON.parse((message as MessageEvent).data));
      if (next.status === 'idle' && next.items.some((item) => item.optimistic)) next = { ...next, status: 'working' };
      feed = next;
      statuses = { ...statuses, [id]: next.status };
    } catch (cause) {
      console.warn('Invalid snapshot event', cause);
    }
  });
  stream.onerror = () => {
    stream.close();
    if (selected !== id) return;
    retry = setTimeout(() => openStream(id, after), 1000);
  };
  source = stream;
}

async function loadEarlier() {
  const id = selected;
  if (!id || loadingMore || !hasMore()) return;
  loadingMore = true;
  try {
    const older = await api.history(id, log[0]?.seq ?? 0, { toTurnStart: true });
    if (selected !== id) return;
    if (older.length === 0) {
      historyExhausted = true;
      return;
    }
    log = [...older, ...log];
    feed = { ...log.reduce(applyEvent, emptyFeedState()), status: feed.status, usage: feed.usage };
  } catch (cause) {
    if (selected === id) fail(cause);
  } finally {
    if (selected === id) loadingMore = false;
  }
}

function hasMore() {
  return !historyExhausted && (log[0]?.seq ?? 1) > 1;
}

function syncSelectedStream(id: string | null) {
  closeStream();
  selected = id;
  log = [];
  loadingMore = false;
  historyExhausted = false;
  feed = emptyFeedState();
  if (!id) return;
  openStream(id);
  return () => closeStream();
}

function ensureSelectedSession(id: string | null) {
  if (!id) {
    selectedSession = null;
    return;
  }
  const known = sessions.find((session) => session.id === id);
  if (known) {
    selectedLookup.add(id);
    selectedSession = known;
    return;
  }
  if (loading || selectedLookup.has(id)) return;
  selectedLookup.add(id);
  void api.listSessionsPage({ q: id, limit: 1 }).then((loadedPage) => {
    if (selected !== id) {
      selectedLookup.delete(id);
      return;
    }
    const found = loadedPage.sessions.find((session) => session.id === id) ?? null;
    if (!found) return;
    selectedSession = found;
    sessions = mergeSessions(sessions, [found]);
  }).catch((cause) => {
    selectedLookup.delete(id);
    if (selected === id) fail(cause);
  });
}

function loadProjectSessionCount(projectId: string) {
  const token = ++projectCountToken;
  void api.listSessionsPage({ projectId, limit: 1, offset: 0 }).then((loaded) => {
    if (token === projectCountToken) projectSessionCount = loaded.total;
  }).catch(fail);
}

export const sessionRuntime = {
  get projects() { return projects; },
  set projects(value: Project[]) { projects = value; },
  get sessions() { return sessions; },
  set sessions(value: Session[]) { sessions = value; },
  get models() { return models; },
  set models(value: Model[]) { models = value; },
  get settings() { return settings; },
  set settings(value: SettingsDto) { settings = value; },
  get log() { return log; },
  set log(value: SessionEvent[]) { log = value; },
  get feed() { return feed; },
  set feed(value: FeedState) { feed = value; },
  get loadingMore() { return loadingMore; },
  get historyExhausted() { return historyExhausted; },
  get hasMore() { return hasMore(); },
  get statuses() { return statuses; },
  set statuses(value: Record<string, SessionStatus>) { statuses = value; },
  get builds() { return builds; },
  get loading() { return loading; },
  get pluginsReady() { return pluginsReady; },
  get error() { return error; },
  set error(value: string) { error = value; },
  get sessionQueryFilter() { return sessionQueryFilter; },
  get sessionsHasMore() { return sessionsHasMore; },
  get sessionsTotal() { return sessionsTotal; },
  get sessionsLoadingMore() { return sessionsLoadingMore; },
  get sessionsProjectId() { return sessionsProjectId; },
  get selectedSession() { return selectedSession; },
  set selectedSession(value: Session | null) { selectedSession = value; },
  get projectSessionCount() { return projectSessionCount; },
  get selected() { return selected; },
  set selected(value: string | null) { selected = value; },
  get activeProjectId() { return activeProjectId; },
  set activeProjectId(value: string | null) { activeProjectId = value; },
  get inFlightSends() { return inFlightSends; },
  get hydrating() { return hydrating; },
  set inFlightSends(value: number) { inFlightSends = value; },
  fail,
  boot,
  openStatusStream,
  closeStatusStream,
  syncBuildPolling,
  loadProjectSessions,
  refreshSessions,
  handleSessionFilterChange,
  loadMoreSessions,
  openStream,
  closeStream,
  flushVisible,
  loadEarlier,
  syncSelectedStream,
  ensureSelectedSession,
  loadProjectSessionCount,
  reset
};
