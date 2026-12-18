<script lang="ts">
  import '../app.css';
  import { beforeNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import { api, eventsUrl, statusEventsUrl } from '$lib/api';
  import { pollBuilds } from '$lib/buildPoll';
  import type {
    BuildSummary,
    Model,
    Project,
    Session,
    SessionEvent,
    SessionStatus,
    Settings as SettingsDto
  } from '$lib/api/types';
  import { slideDown } from '$lib/motion';
  import Tooltip from '$lib/components/ui/tooltip.svelte';
  import Toast from '$lib/components/ui/toast.svelte';
  import { playAlert, registerWorker, reportVisible, unlockSound } from '$lib/notify';
  import SessionDialog from '$lib/components/SessionDialog.svelte';
  import CacheView from '$lib/components/CacheView.svelte';
  import SpecView from '$lib/components/SpecView.svelte';
  import Composer from '$lib/components/Composer.svelte';
  import SessionSplitPane from '$lib/components/SessionSplitPane.svelte';
  import { isOneShot } from '$lib/composer';
  import Feed from '$lib/components/Feed.svelte';
  import SessionFind from '$lib/components/SessionFind.svelte';
  import DraftSession from '$lib/components/DraftSession.svelte';
  import NewSessionDialog from '$lib/components/NewSessionDialog.svelte';
  import Providers from '$lib/components/Providers.svelte';
  import Usage from '$lib/components/Usage.svelte';
  import Skills from '$lib/components/Skills.svelte';
  import SkillDetail from '$lib/components/SkillDetail.svelte';
  import Settings from '$lib/components/Settings.svelte';
  import Status from '$lib/components/Status.svelte';
  import Plugins from '$lib/components/Plugins.svelte';
  import Prompts from '$lib/components/Prompts.svelte';
  import { handlePluginsChanged, pluginStore, refreshPlugins, reloadPlugin } from '$lib/plugins/store.svelte';
  import PluginMount from '$lib/components/PluginMount.svelte';
  import PluginGate from '$lib/components/PluginGate.svelte';
  import { syncExternalPluginSlots } from '$lib/plugins/builtins';
  import { resolveSlot, addComposerContext, removeComposerContext, clearComposerContext, restoreComposerContext, composerContextChips, clearPluginComposerContext } from '$lib/plugins/slots.svelte';
  import { resolveIcon } from '$lib/plugins/types';
  import ProjectBar from '$lib/components/ProjectBar.svelte';
  import SessionList from '$lib/components/SessionList.svelte';
  import FigcraftView from '$lib/components/FigcraftView.svelte';
  import Sidebar from '$lib/components/Sidebar.svelte';
  import CommandPalette, { type Command } from '$lib/components/CommandPalette.svelte';
  import SettingsMenu from '$lib/components/SettingsMenu.svelte';
  import SettingsShell from '$lib/components/SettingsShell.svelte';
  import SettingsContent from '$lib/components/SettingsContent.svelte';
  import ProjectPage from '$lib/components/ProjectPage.svelte';
  import SessionMenu from '$lib/components/SessionMenu.svelte';
  import QuotaLine from '$lib/components/QuotaLine.svelte';
  import { quotaProvider } from '$lib/models';
  import Activity from '@lucide/svelte/icons/activity';
  import Braces from '@lucide/svelte/icons/braces';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import FileText from '@lucide/svelte/icons/file-text';
  import FolderClosed from '@lucide/svelte/icons/folder-closed';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Link from '@lucide/svelte/icons/link';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import PanelRight from '@lucide/svelte/icons/panel-right';
  import Plus from '@lucide/svelte/icons/plus';
  import Plug from '@lucide/svelte/icons/plug';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Search from '@lucide/svelte/icons/search';
  import SettingsIcon from '@lucide/svelte/icons/settings';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import { applyEvent, applySnapshot, emptyFeedState, statusOf, type FeedState } from '$lib/feed';
  import { loadToTurnStart } from '$lib/history';
  import { chosenWindow, contextPct } from '$lib/contextMeter';
  import { splitAttachments, toPromptFile, toPromptImage } from '$lib/images';
  import { modelIconId } from '$lib/brands';
  import { afterProjectDelete, afterSessionDeletePath, cachePath, chosenDraftModel, designPath, missingSessionPath, newPath, newSessionProjects, projectPath, projectSwitchPath, projectTabOf, projectTabRedirect, sessionPath, skillPath, specPath, viewOf, viewPath, type Page, type View } from '$lib/route';
  import { registerWickDesignSystem } from '$lib/design-system';

  if (typeof window !== 'undefined') registerWickDesignSystem();

  let { children } = $props();
  let skillPathText = $state('');
  let projects = $state<Project[]>([]);
  let sessions = $state<Session[]>([]);
  let models = $state<Model[]>([]);
  let detailsOpen = $state(false);
  let detailsTab = $state<'model' | 'context'>('model');
  let sidebarOpen = $state(true);
  let autoCollapsedOpen = $state(false);
  let paletteOpen = $state(false);
  let findOpen = $state(false);
  let findJump = $state<{ id: string; n: number } | null>(null);
  let jumpSeq = 0;
  let settings = $state<SettingsDto>({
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
  });
  let log = $state<SessionEvent[]>([]);
  let feed = $state<FeedState>(emptyFeedState());
  let loadingMore = $state(false);
  let historyExhausted = $state(false);
  let statuses = $state<Record<string, SessionStatus>>({});
  let builds = $state<Map<string, BuildSummary>>(new Map());
  let loading = $state(true);
  let pluginsReady = $state(false);
  let error = $state('');
  let newOpen = $state(false);
  let newProject = $state(false);
  let draftModel = $state('');
  let draftProject: string | null = null;
  let settingsSaving = $state(false);
  let rightPanelOpen = $state(false);
  let settingsOpen = $state(false);
  let headerHeight = $state(0);
  let activeRightPanelId = $state<string | null>(null);
  let rightPanelBack: (() => void) | null = null;
  let seenEnabledPlugins = new Set<string>();
  let source: EventSource | null = null;
  let statusSource: EventSource | null = null;
  let sessionsRefreshedAt = 0;
  let sessionQueryFilter = $state<{ q: string; sinceMs?: number; activeOnly?: boolean }>({ q: '' });
  let sessionsHasMore = $state(false);
  let sessionsTotal = $state(0);
  let sessionsLoadingMore = $state(false);
  let sessionsRootOffset = $state(0);
  let sessionsProjectId: string | null = null;
  let selectedSession = $state<Session | null>(null);
  const selectedLookup = new Set<string>();
  let sessionRequestToken = 0;
  let projectSessionCount = $state(0);
  let projectCountToken = 0;
  let retry: ReturnType<typeof setTimeout> | null = null;
  let frame: number | null = null;
  let flush: (() => void) | null = null;
  let sendChain: Promise<void> = Promise.resolve();
  let inFlightSends = 0;
  let optSeq = 0;
  const PAGE = 8;
  const SESSION_PAGE_SIZE = 10;
  const view = $derived<View>(viewOf(page.route.id));
  const selected = $derived(page.params.session ?? null);
  const designSession = $derived(view === 'design' ? page.url.searchParams.get('session') : null);
  const hasMore = $derived(!historyExhausted && (log[0]?.seq ?? 1) > 1);
  const current = $derived(sessions.find((session) => session.id === selected) ?? (selectedSession?.id === selected ? selectedSession : null));
  const scope = $derived(page.params.project ?? null);
  const listed = $derived(newSessionProjects(scope, projects));
  const projectTab = $derived(projectTabOf(page.params.tab));
  const navKey = $derived(view === 'project' ? 'project' : view);
  const designAvailable = $derived(pluginsReady && resolveSlot('sidebar.nav').some((item) => item.id === 'core.sidebar.design'));
  const pluginPage = $derived.by(() => {
    const id = view === 'plugin' ? page.params.pluginId ?? null : null;
    const entry = id ? pluginStore.plugins.find((plugin) => plugin.id === id) ?? null : null;
    const slot = id ? resolveSlot('page.view').find((item) => item.externalPluginId === id) ?? null : null;
    const ui = entry?.manifest?.ui;
    const uiEntry = ui && typeof ui === 'object' ? (ui as { entry?: string; css?: string | null }) : null;
    return {
      id,
      entry,
      mountEntry: slot?.entry ?? uiEntry?.entry ?? null,
      mountCss: slot?.css ?? uiEntry?.css ?? null,
      heading: slot?.title ?? entry?.manifest?.title ?? id ?? 'Plugin'
    };
  });
  const rightPanels = $derived(pluginsReady ? resolveSlot('session.rightPanel') : []);
  const composerActions = $derived(pluginsReady ? resolveSlot('session.composer.actions') : []);
  const headerActions = $derived(pluginsReady ? resolveSlot('session.header.actions') : []);
  const contextChips = $derived(composerContextChips());
  const autoCollapse = $derived(
    view === 'settings' || view === 'providers' || view === 'usage' || view === 'status' ||
      view === 'plugins' || view === 'prompts' || view === 'plugin' ||
      (view === 'project' && projectTab !== 'sessions')
  );
  const sidebarCollapsed = $derived(autoCollapse ? !autoCollapsedOpen : !sidebarOpen);
  $effect(() => {
    if (page.url.pathname) autoCollapsedOpen = false;
  });
  $effect(() => {
    document.documentElement.style.setProperty('--app-header-height', `${headerHeight || 54}px`);
  });
  function toggleRightPanel() {
    if (!rightPanelOpen && !activeRightPanelId) activeRightPanelId = 'core.hub';
    rightPanelOpen = !rightPanelOpen;
  }

  function setRightPanelBack(handler: (() => void) | null) {
    rightPanelBack = handler;
  }
  function toggleSessionMenu() {
    if (rightPanelOpen) {
      rightPanelOpen = false;
      return;
    }
    activeRightPanelId = 'core.hub';
    rightPanelOpen = true;
  }
  $effect(() => {
    if (!scope) return;
    const target = projectTabRedirect(scope, view);
    if (target) void goto(target, { replaceState: true });
  });

  let wide = $state(false);
  $effect(() => {
    const query = window.matchMedia('(min-width: 1024px)');
    const update = () => (wide = query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  });
  $effect(() => {
    if (wide && scope && view === 'project' && projectTab === 'sessions') void goto(projectPath(scope, 'general'), { replaceState: true });
  });

  beforeNavigate((navigation) => {
    if (view === 'design' && navigation.to && !navigation.willUnload && navigation.to.url.pathname !== page.url.pathname) {
      navigation.cancel();
      window.location.assign(navigation.to.url.href);
      return;
    }
    if (settingsOpen) {
      settingsOpen = false;
      if (navigation.type === 'popstate') {
        navigation.cancel();
        return;
      }
    }
    if (rightPanelOpen) {
      rightPanelOpen = false;
      if (navigation.type === 'popstate') navigation.cancel();
    }
  });
  const projectOf = $derived(projects.find((project) => project.id === current?.projectId) ?? null);
  const scopeProject = $derived(projects.find((project) => project.id === scope) ?? null);
  let lastProject = $state<string | null>(null);
  try { lastProject = localStorage.getItem('wick-loop:last-project'); } catch {}
  $effect(() => {
    if (!scope) return;
    lastProject = scope;
    try { localStorage.setItem('wick-loop:last-project', scope); } catch {}
  });
  $effect(() => {
    syncExternalPluginSlots(pluginStore.plugins);
  });
  $effect(() => {
    const enabled = new Set(pluginStore.plugins.filter((plugin) => plugin.enabled).map((plugin) => plugin.id));
    for (const id of seenEnabledPlugins) {
      if (!enabled.has(id)) clearPluginComposerContext(id);
    }
    seenEnabledPlugins = enabled;
  });
  $effect(() => {
    if (!pluginStore.loaded || !pluginStore.isEnabled('plugin.spec')) {
      builds = new Map();
      return;
    }
    return pollBuilds(api.builds, (next) => (builds = next));
  });
  $effect(() => {
    if (
      rightPanelOpen &&
      activeRightPanelId &&
      !activeRightPanelId.startsWith('core.') &&
      !rightPanels.some((panel) => panel.id === activeRightPanelId)
    ) {
      rightPanelOpen = false;
      activeRightPanelId = null;
    }
  });
  const rememberedProject = $derived(projects.find((project) => project.id === lastProject) ?? null);
  const activeProject = $derived(scopeProject ?? projectOf ?? rememberedProject ?? projects[0] ?? null);
  const settingsSession = $derived.by(() => {
    if (current && activeProject && current.projectId === activeProject.id) return current;
    if (!activeProject) return null;
    return [...sessions]
      .filter((session) => session.projectId === activeProject.id)
      .sort((a, b) => b.updatedAt - a.updatedAt)[0] ?? null;
  });
  const editorPanelId = $derived(rightPanels.find((panel) => panel.externalPluginId === 'wickslate')?.id ?? null);
  const issuesPanelId = $derived(rightPanels.find((panel) => panel.id === 'issues')?.id ?? null);
  const editorDisabledReason = $derived(!settingsSession ? 'No session yet' : !editorPanelId ? 'Editor is unavailable' : '');
  const issuesDisabledReason = $derived(!settingsSession ? 'No session yet' : !issuesPanelId ? 'Issues is unavailable' : '');
  const draftOf = $derived(models.find((model) => model.id === draftModel) ?? null);
  const working = $derived(feed.status === 'working');
  const currentModel = $derived(models.find((model) => model.id === current?.model) ?? null);
  const liveThinking = $derived(currentModel?.source !== 'agy' && currentModel?.source !== 'claude');
  const contextSize = $derived(chosenWindow(currentModel?.context_window, feed.usage?.window));
  const contextPctValue = $derived(contextPct({ used: feed.usage?.used ?? 0, size: contextSize }));


  const fail = (cause: unknown) => (error = cause instanceof Error ? cause.message : String(cause));
  $effect(() => {
    const project = activeProject;
    if (view !== 'project' || !project) return;
    const token = ++projectCountToken;
    void api.listSessionsPage({ projectId: project.id, limit: 1, offset: 0 }).then((loaded) => {
      if (token === projectCountToken) projectSessionCount = loaded.total;
    }).catch(fail);
  });

  $effect(() => {
    const projectId = activeProject?.id ?? null;
    if (loading || !projectId || projectId === sessionsProjectId) return;
    void loadProjectSessions(projectId);
  });

  onMount(() => {
    try {
      sidebarOpen = localStorage.getItem('wick.sidebar') !== 'closed';
    } catch {}
    const keys = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        paletteOpen = !paletteOpen;
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'b') {
        event.preventDefault();
        toggleSidebar();
      } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f' && view === 'session' && current) {
        event.preventDefault();
        findOpen = true;
      }
      unlockSound();
    };
    const flushVisible = () => {
      if (document.visibilityState === 'visible') flush?.();
    };
    void boot();
    openStatusStream();
    void registerWorker();
    window.addEventListener('pointerdown', unlockSound, { once: true });
    window.addEventListener('keydown', keys);
    document.addEventListener('visibilitychange', flushVisible);
    window.addEventListener('focus', flushVisible);
    return () => {
      closeStream();
      statusSource?.close();
      window.removeEventListener('pointerdown', unlockSound);
      window.removeEventListener('keydown', keys);
      document.removeEventListener('visibilitychange', flushVisible);
      window.removeEventListener('focus', flushVisible);
    };

  });
  async function boot() {
    try {
      const [loadedProjects, loadedModels, loadedSettings] = await Promise.all([
        api.listProjects(),
        api.listModels(),
        api.getSettings(),
        refreshPlugins().finally(() => { pluginsReady = true; })
      ]);
      const scoped = scope ? loadedProjects.find((project) => project.id === scope) ?? null : null;
      const remembered = lastProject ? loadedProjects.find((project) => project.id === lastProject) ?? null : null;
      const project = scoped ?? remembered ?? loadedProjects[0] ?? null;
      const loadedPage = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, 0, project?.id ?? null));
      projects = loadedProjects;
      sessions = loadedPage.sessions;
      sessionsHasMore = loadedPage.hasMore;
      sessionsTotal = loadedPage.total;
      sessionsRootOffset = rootCount(loadedPage.sessions);
      sessionsProjectId = project?.id ?? null;
      models = loadedModels;
      settings = loadedSettings;
      const wanted = page.params.session;
      if (view === 'session' && wanted && !sessions.some((session) => session.id === wanted)) {
        const lookup = await api.listSessionsPage({ q: wanted, limit: 1 });
        const found = lookup.sessions.find((session) => session.id === wanted) ?? null;
        if (found) {
          selectedLookup.add(wanted);
          selectedSession = found;
          sessions = mergeSessions(sessions, [found]);
        }
      }
      const redir = missingSessionPath(sessions, view, wanted);
      if (redir) await goto(redir, { replaceState: true });
    } catch (cause) {
      fail(cause);
    } finally {
      loading = false;
    }
  }

  function closeStream() {
    if (retry) clearTimeout(retry);
    retry = null;
    if (frame !== null) cancelAnimationFrame(frame);
    frame = null;
    flush?.();
    flush = null;
    source?.close();
    source = null;
  }

  function openStatusStream() {
    const stream = new EventSource(statusEventsUrl());
    let queued: Record<string, SessionStatus> = {};
    let scheduled = false;
    const apply = () => {
      scheduled = false;
      const batch = queued;
      queued = {};
      const changed = Object.entries(batch).filter(([id, state]) => statuses[id] !== state);
      if (changed.length > 0) statuses = { ...statuses, ...Object.fromEntries(changed) };
      const known = new Set(sessions.map((session) => session.id));
      if (Object.keys(batch).some((id) => !known.has(id))) void refreshSessions();
    };
    stream.addEventListener('status', (message) => {
      try {
        const frame = JSON.parse((message as MessageEvent).data) as {
          sessionId: string;
          status?: { state?: unknown };
        };
        queued[frame.sessionId] = statusOf(frame.status?.state);
        if (!scheduled) {
          scheduled = true;
          requestAnimationFrame(apply);
        }
      } catch {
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
    filter: typeof sessionQueryFilter,
    limit: number,
    offset: number,
    projectId: string | null | undefined = activeProject?.id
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

  async function loadProjectSessions(projectId: string) {
    const token = ++sessionRequestToken;
    sessionsProjectId = projectId;
    sessionsRootOffset = 0;
    sessionsHasMore = false;
    sessionsTotal = 0;
    sessionsLoadingMore = false;
    sessions = [];
    try {
      const page = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, 0, projectId));
      if (token !== sessionRequestToken) return;
      const active = selectedSession?.id === selected ? selectedSession : null;
      sessions = mergeSessions(page.sessions, active && active.projectId === projectId ? [active] : []);
      sessionsRootOffset = rootCount(page.sessions);
      sessionsHasMore = page.hasMore;
      sessionsTotal = page.total;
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
      const page = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, limit, 0));
      if (token !== sessionRequestToken) return;
      sessions = mergeSessions(sessions, page.sessions);
      sessionsTotal = page.total;
      sessionsHasMore = page.hasMore;
    } catch (cause) {
      fail(cause);
    }
  }

  async function handleSessionFilterChange(next: { q: string; sinceMs?: number; activeOnly?: boolean }) {
    sessionRequestToken += 1;
    const token = sessionRequestToken;
    sessionQueryFilter = { ...next };
    sessionsLoadingMore = false;
    try {
      const page = await api.listSessionsPage(sessionPageQuery(next, SESSION_PAGE_SIZE, 0));
      if (token !== sessionRequestToken) return;
      sessions = mergeSessions([], page.sessions);
      sessionsRootOffset = rootCount(page.sessions);
      sessionsHasMore = page.hasMore;
      sessionsTotal = page.total;
    } catch (cause) {
      if (token === sessionRequestToken) fail(cause);
    }
  }

  async function loadMoreSessions() {
    if (!sessionsHasMore || sessionsLoadingMore) return;
    const token = sessionRequestToken;
    sessionsLoadingMore = true;
    try {
      const page = await api.listSessionsPage(sessionPageQuery(sessionQueryFilter, SESSION_PAGE_SIZE, sessionsRootOffset));
      if (token !== sessionRequestToken) return;
      sessions = mergeSessions(sessions, page.sessions);
      sessionsRootOffset += rootCount(page.sessions);
      sessionsHasMore = page.hasMore;
      sessionsTotal = page.total;
    } catch (cause) {
      if (token === sessionRequestToken) fail(cause);
    } finally {
      if (token === sessionRequestToken) sessionsLoadingMore = false;
    }
  }

  function openStream(id: string, startAfter = 0) {
    if (selected !== id) return;
    closeStream();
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
    };
    const schedule = () => {
      if (flush) return;
      flush = () => {
        if (frame !== null) cancelAnimationFrame(frame);
        apply();
      };
      frame = requestAnimationFrame(flush);
    };
    const stream = new EventSource(eventsUrl(id, after, after === 0 ? PAGE : 0));
    stream.onmessage = (message) => {
      try {
        const event = JSON.parse(message.data) as SessionEvent;
        if (event.sessionId !== id) return;
        pending.push(event);
        after = Math.max(after, event.seq);
        schedule();
      } catch {
      }
    };
    stream.addEventListener('snapshot', (message) => {
      apply();
      if (selected !== id) return;
      try {
        const next = applySnapshot(feed, JSON.parse((message as MessageEvent).data));
        feed = next;
        statuses = { ...statuses, [id]: next.status };
      } catch {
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
    if (!id || loadingMore || !hasMore) return;
    loadingMore = true;
    try {
      const next = await loadToTurnStart(log, (before, limit) => api.history(id, before, limit), PAGE);
      if (selected !== id) return;
      if (next.length === log.length) {
        historyExhausted = true;
        return;
      }
      log = next;
      feed = { ...log.reduce(applyEvent, emptyFeedState()), status: feed.status, usage: feed.usage };
    } catch (cause) {
      fail(cause);
    } finally {
      loadingMore = false;
    }
  }

  function select(id: string) {
    const pick = sessions.find((session) => session.id === id);
    if (pick) void goto(sessionPath(pick.projectId, id));
  }

  function toggleSidebar() {
    if (autoCollapse) {
      autoCollapsedOpen = !autoCollapsedOpen;
      return;
    }
    sidebarOpen = !sidebarOpen;
    try {
      localStorage.setItem('wick.sidebar', sidebarOpen ? 'open' : 'closed');
    } catch {}
  }

  function openView(next: Page) {
    void goto(viewPath(activeProject?.id ?? null, next));
  }

  function openProjectPanel(panelId: string | null) {
    if (!panelId || !settingsSession) return;
    settingsOpen = false;
    if (view === 'session' && current?.id === settingsSession.id) {
      activeRightPanelId = panelId;
      rightPanelOpen = true;
      return;
    }
    const session = settingsSession;
    void goto(sessionPath(session.projectId, session.id)).then(() => {
      activeRightPanelId = panelId;
      rightPanelOpen = true;
    });
  }

  function openCache() {
    if (!current) return;
    detailsOpen = false;
    void goto(cachePath(current.projectId, current.id));
  }
  $effect(() => {
    reportVisible(selected);
    return () => reportVisible(null);
  });

  $effect(() => {
    const id = selected;
    log = [];
    historyExhausted = false;
    feed = emptyFeedState();
    findOpen = false;
    findJump = null;
    if (!id) {
      closeStream();
      return;
    }
    openStream(id);
    return () => closeStream();
  });
  $effect(() => {
    const id = selected;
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
    void api.listSessionsPage({ q: id, limit: 1 }).then((page) => {
      const found = page.sessions.find((session) => session.id === id) ?? null;
      if (!found) return;
      selectedSession = found;
      sessions = mergeSessions(sessions, [found]);
    }).catch(fail);
  });

  function jumpTo(id: string) {
    findJump = { id, n: ++jumpSeq };
  }

  function startSession() {
    if (activeProject) return void goto(newPath(activeProject.id));
    newProject = true;
    newOpen = true;
  }

  $effect(() => {
    if (view !== 'new' || !models.length || draftProject === scope) return;
    draftProject = scope;
    draftModel = chosenDraftModel(models, settings.default_model);
  });

  async function sendDraft(text: string, files: File[], thoughtLevel: string) {
    const projectId = activeProject?.id;
    if (!projectId) throw new Error('Choose a Project first.');
    if (!draftModel) throw new Error('Choose a model first.');
    const split = splitAttachments(files);
    const images = await Promise.all(split.images.map(toPromptImage));
    const documents = await Promise.all(split.files.map(toPromptFile));
    const created = await api.createSession(projectId, undefined, draftModel, thoughtLevel || undefined);
    sessions = [created, ...sessions];
    await api.prompt(created.id, text, images, documents);
    try { localStorage.removeItem(`wick-loop:draft:draft:${projectId}`); } catch {}
    await goto(sessionPath(projectId, created.id));
  }

  async function createSession(input: {
    projectId?: string;
    root?: string;
    model?: string;
    thoughtLevel?: string;
  }) {
    let projectId = input.projectId;
    if (input.root) {
      const name = input.root.split('/').filter(Boolean).at(-1) ?? 'project';
      const project = await api.createProject(name, input.root);
      projects = [...projects, project];
      projectId = project.id;
    }
    if (!projectId) throw new Error('Choose a Project or enter a path.');
    await goto(newPath(projectId));
  }

  async function cloneProject(repo: string, location: string) {
    const project = await api.cloneProject(repo, location);
    projects = [...projects, project];
    await goto(newPath(project.id));
  }

  function selectProject(id: string) {
    void goto(projectSwitchPath(id, sessions, view, projectTab));
  }
  async function renameSession(session: Session, title: string) {
    if (title === session.title) return;
    try {
      const updated = await api.updateSession(session.id, { title });
      sessions = sessions.map((item) => (item.id === session.id ? updated : item));
    } catch (cause) {
      fail(cause);
    }
  }

  async function deleteSession(session: Session) {
    try {
      await api.deleteSession(session.id);
      sessions = sessions.filter((item) => item.id !== session.id);
      const nextPath = afterSessionDeletePath(sessions, session.id, selected, session.projectId);
      if (nextPath) await goto(nextPath);
    } catch (cause) {
      fail(cause);
    }
  }

  async function deleteProject(project: Project) {
    await api.deleteProject(project.id);
    projects = projects.filter((existing) => existing.id !== project.id);
    sessions = sessions.filter((session) => session.projectId !== project.id);
    await goto(afterProjectDelete(projects));
  }

  async function sendPrompt(text: string, files: File[]) {
    const targetSession = selected;
    if (!targetSession) throw new Error('Select a Session first.');
    const isSteer = working || inFlightSends > 0;
    const optId = `opt-${++optSeq}`;
    const split = splitAttachments(files);
    const imagesCount = split.images.length || undefined;
    feed = {
      ...feed,
      status: isSteer ? feed.status : 'working',
      items: [
        ...feed.items,
        isSteer
          ? { id: optId, kind: 'steer', text, imagesCount, route: 'pending', optimistic: true }
          : { id: optId, kind: 'user', text, imagesCount, optimistic: true }
      ]
    };
    if (!isSteer) statuses = { ...statuses, [targetSession]: 'working' };
    inFlightSends += 1;
    const job = sendChain
      .catch(() => {})
      .then(async () => {
        const images = await Promise.all(split.images.map(toPromptImage));
        const documents = await Promise.all(split.files.map(toPromptFile));
        if (isSteer) await api.steer(targetSession, text, images, documents);
        else await api.prompt(targetSession, text, images, documents);
      });
    sendChain = job;
    try {
      await job;
    } catch (cause) {
      if (selected === targetSession) {
        const hadOtherWork = working && inFlightSends > 1;
        feed = {
          ...feed,
          items: feed.items.filter((item) => item.id !== optId),
          status: !isSteer && !hadOtherWork ? 'idle' : feed.status
        };
        if (!isSteer && !hadOtherWork) statuses = { ...statuses, [targetSession]: 'idle' };
      }
      throw cause;
    } finally {
      inFlightSends = Math.max(0, inFlightSends - 1);
    }
  }

  async function applyModel(input: { model: string; thoughtLevel: string }) {
    if (!selected) throw new Error('Select a Session first.');
    const updated = await api.updateSession(selected, input);
    sessions = sessions.map((item) => item.id === updated.id ? updated : item);
  }

  async function cancel() {
    if (!selected) return;
    try {
      await api.cancel(selected);
      feed = { ...feed, status: 'idle' };
      statuses = { ...statuses, [selected]: 'idle' };
    } catch (cause) {
      fail(cause);
    }
  }

  async function saveSettings(next: SettingsDto) {
    const previous = settings;
    settings = next;
    settingsSaving = true;
    try {
      settings = await api.updateSettings(next);
    } catch (cause) {
      settings = previous;
      fail(cause);
    } finally {
      settingsSaving = false;
    }
  }

  const heading = $derived(
    view === 'new' ? 'New session'
    : view === 'settings' ? 'Settings'
    : view === 'status' ? 'Status'
    : view === 'providers' ? 'Providers'
    : view === 'plugins' ? 'Plugins'
    : view === 'skill' ? decodeURIComponent(page.params.name ?? 'Skills')
    : view === 'skills' ? 'Skills'
    : view === 'usage' ? 'Usage'
    : view === 'prompts' ? 'Prompts'
    : view === 'plugin' ? pluginPage.heading
    : view === 'design' ? 'Design Canvas · FigCraft'
    : (current?.title ?? 'Wick')
  );

  const TAB_LABEL: Record<string, string> = {
    general: 'Project general',
    rules: 'Project rules',
    mcp: 'MCP tools',
    env: 'Environment',
    skills: 'Project Skills'
  };

  const paletteSessions = $derived(
    sessions
      .filter((session) => !activeProject || session.projectId === activeProject.id)
      .sort((a, b) => b.updatedAt - a.updatedAt)
      .slice(0, 120)
  );

  const commandPlugin: Record<string, string> = {
    spec: 'plugin.spec',
    cache: 'plugin.cache',
    status: 'plugin.status',
    usage: 'plugin.usage',
    'tab-skills': 'plugin.skills'
  };
  const commandEnabled = (id: string) => !commandPlugin[id] || (pluginsReady && pluginStore.isEnabled(commandPlugin[id]));
  const paletteCommands = $derived<Command[]>([
    { id: 'new', label: 'New session', group: 'Actions', icon: Plus, run: startSession },
    { id: 'sidebar', label: sidebarOpen ? 'Hide sidebar' : 'Show sidebar', group: 'Actions', hint: '⌘B', icon: PanelLeft, run: toggleSidebar },
    { id: 'reload', label: 'Reload app', group: 'Actions', hint: 'Refresh', icon: RotateCw, run: () => window.location.reload() },
    ...(current
      ? [
          {
            id: 'copy-link',
            label: 'Copy Session link',
            group: 'Actions',
            hint: 'Clipboard',
            icon: Link,
            run: () => void navigator.clipboard?.writeText(`${location.origin}${sessionPath(current.projectId, current.id)}`)
          },
          { id: 'spec', label: 'Open Spec', group: 'Views', hint: 'Session', icon: FileText, run: () => void goto(specPath(current.projectId, current.id)) },
          { id: 'cache', label: 'Open Cache', group: 'Views', hint: 'Session', icon: Gauge, run: openCache }
        ]
      : []),
    ...projects
      .filter((project) => project.id !== activeProject?.id)
      .map((project) => ({
        id: `project-${project.id}`,
        label: project.name,
        group: 'Projects',
        hint: project.root,
        icon: FolderClosed,
        run: () => void goto(projectPath(project.id, 'general'))
      })),
    { id: 'status', label: 'Status', group: 'Views', icon: Activity, run: () => openView('status') },
    { id: 'usage', label: 'Usage', group: 'Views', icon: ChartColumn, run: () => openView('usage') },
    { id: 'providers', label: 'Providers', group: 'Views', icon: Plug, run: () => openView('providers') },
    { id: 'settings', label: 'Settings', group: 'Views', icon: SettingsIcon, run: () => openView('settings') },
    ...(activeProject && designAvailable
      ? [{ id: 'design', label: 'Design Canvas', group: 'Views', hint: activeProject.name, icon: Sparkles, run: () => void goto(designPath(activeProject.id, current?.id ?? designSession)) }]
      : []),
    ...(activeProject
      ? (['general', 'rules', 'mcp', 'env', 'skills'] as const).map((tab) => ({
          id: `tab-${tab}`,
          label: TAB_LABEL[tab],
          group: 'Project',
          hint: activeProject.name,
          icon: { general: SlidersHorizontal, rules: ScrollText, mcp: Plug, env: Braces, skills: Sparkles }[tab],
          run: () => void goto(projectPath(activeProject.id, tab))
        }))
      : [])
  ].filter((command) => commandEnabled(command.id)));
</script>

<svelte:head><title>{heading} · Wick</title></svelte:head>

{#snippet pluginView()}
  {#if pluginPage.id && pluginPage.mountEntry}
    <PluginMount
      pluginId={pluginPage.id}
      entry={pluginPage.mountEntry}
      css={pluginPage.mountCss}
      generation={pluginPage.entry?.generation ?? 0}
      hostApiOptions={{ session: { id: selected, projectId: activeProject?.id ?? null } }}
      onReload={() => { if (pluginPage.id) void reloadPlugin(pluginPage.id).catch((cause) => console.warn('Plugin reload failed', cause)); }}
    />
  {:else if pluginPage.entry}
    <div class="grid flex-1 place-items-center p-4 text-[13px] text-fg-3">Plugin has no UI entry.</div>
  {:else}
    <div class="grid flex-1 place-items-center text-[13px] text-fg-3">Loading plugin…</div>
  {/if}
{/snippet}

<div class="flex h-[100dvh] min-h-[100dvh]">
  {#if view !== 'design'}
    <Sidebar
      collapsed={sidebarCollapsed}
      ready={pluginsReady}
      {projects}
      projectId={activeProject?.id ?? null}
      selectedId={selected}
      {models}
      {sessions}
      {statuses}
      {builds}
      hasMore={sessionsHasMore}
      loadingMore={sessionsLoadingMore}
      totalCount={sessionsTotal}
      onloadmore={loadMoreSessions}
      onfilterchange={handleSessionFilterChange}
      onselect={select}
      onrename={(session, title) => void renameSession(session, title)}
      ondelete={(session) => void deleteSession(session)}
      onselectproject={selectProject}
      onnew={startSession}
      onnewproject={() => {
        newProject = true;
        newOpen = true;
      }}
      onprojectsettings={() => activeProject && void goto(projectPath(activeProject.id, 'general'))}
      onsettings={() => openView('settings')}
      ondesign={() => activeProject && void goto(designPath(activeProject.id, current?.id ?? designSession))}
      onnavigate={(href) => void goto(href)}
      onstatus={() => openView('status')}
      onproviders={() => openView('providers')}
      onusage={() => openView('usage')}
      active={navKey}
      oncollapse={toggleSidebar}
      onsearch={() => (paletteOpen = true)}
    />
  {/if}
  <main class="flex min-w-0 flex-1 flex-col safe-pl safe-pr">
    <header bind:offsetHeight={headerHeight} class="flex min-h-[54px] shrink-0 items-center gap-2.5 border-b border-white/[0.07] bg-[#090A0F]/90 px-3.5 safe-pt backdrop-blur-xl">
      {#if view === 'project' && activeProject}
        <ProjectBar
          {projects}
          {sessions}
          {statuses}
          projectId={scope}
          sidebarOpen={!sidebarCollapsed}
          bind:settingsOpen={settingsOpen}
          onselectproject={selectProject}
          onnew={startSession}
          onnewproject={() => {
            newProject = true;
            newOpen = true;
          }}
          onpalette={() => (paletteOpen = true)}
          onproject={() => activeProject && void goto(projectPath(activeProject.id, 'general'))}
          onsettings={() => openView('settings')}
          oneditor={() => openProjectPanel(editorPanelId)}
          onissues={() => openProjectPanel(issuesPanelId)}
          onprompts={() => openView('prompts')}
          onskills={() => openView('skills')}
          onplugins={() => openView('plugins')}
          onstatus={() => openView('status')}
          onproviders={() => openView('providers')}
          onusage={() => openView('usage')}
          {editorDisabledReason}
          {issuesDisabledReason}
          active={projectTab === 'sessions' ? '' : 'project'}
        />
      {:else}
        {#if activeProject}
          <a class="grid size-9 max-sm:size-11 shrink-0 place-items-center rounded-lg text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1 lg:hidden" href={projectPath(activeProject.id, 'sessions')} aria-label="Back to Sessions" title="Sessions" onclick={(event) => {
            if (settingsOpen) {
              event.preventDefault();
              settingsOpen = false;
              return;
            }
            if (!rightPanelOpen) return;
            event.preventDefault();
            if (rightPanelBack) rightPanelBack();
            else rightPanelOpen = false;
          }}><ChevronLeft size={16} /></a>
        {/if}
        <SessionMenu session={current} project={projectOf} baseUrl={settings.base_url}>
          <h1 class="truncate font-display text-[14.5px] font-semibold tracking-[-0.01em] text-fg-1">
            {heading}
          </h1>
          <div class="truncate text-[11.5px] text-fg-3">
            {#if view === 'new'}
              {scopeProject?.name ?? ''}<span class="max-sm:hidden"> · {scopeProject?.root ?? ''}</span>
            {:else if view === 'skill'}
              {skillPathText}
            {:else if view === 'project'}
              / Project settings
            {:else if view === 'design' && activeProject}
              {activeProject.name}<span class="max-sm:hidden"> · {activeProject.root}</span>
            {:else if view === 'session' && projectOf}
              <span class="hidden sm:inline">{projectOf.name} · {projectOf.root}</span>
              <button
                type="button"
                class="inline-flex min-w-0 items-center gap-1.5 font-mono text-[10px] font-medium tracking-[0.02em] text-[#FFB37A] sm:hidden"
                aria-label="Open context details"
                title="Context usage"
                onpointerdown={(event) => event.stopPropagation()}
                onclick={(event) => { event.stopPropagation(); detailsTab = 'context'; detailsOpen = true; }}
              >
                <span class="size-1.5 shrink-0 rounded-full bg-[#FF7A3D] shadow-[0_0_8px_rgba(255,122,61,0.8)]" aria-hidden="true"></span>
                <span class="truncate">{projectOf.name} · {contextPctValue}% ctx</span>
              </button>
            {/if}
          </div>
        </SessionMenu>
      {/if}

      <div class="ml-auto flex shrink-0 items-center gap-1.5">
        {#if view === 'session' && current}
          <button
            type="button"
            aria-label="Open session menu"
            aria-expanded={rightPanelOpen}
            class="ui-press grid size-11 shrink-0 place-items-center rounded-xl border transition-colors sm:hidden {rightPanelOpen
              ? 'border-[#FF7A3D]/35 bg-[#1E2334] text-[#FFB37A]'
              : 'border-white/[0.08] bg-[#131620] text-fg-4'}"
            onclick={toggleSessionMenu}
          >
            <PanelRight class="size-4" />
          </button>
        {/if}
        <div class="flex items-center gap-1.5 {view === 'session' ? 'max-sm:hidden' : ''}">
        {#if view === 'session'}
          <div class="hidden sm:block">
            <QuotaLine provider={quotaProvider(currentModel)} {working} />
          </div>
        {/if}
        <Tooltip
          label="Command palette"
          shortcut="⌘K"
          class="ui-press hidden h-8 shrink-0 items-center gap-2 rounded-xl border border-white/[0.08] bg-[#131620] px-2.5 text-[12px] text-fg-3 transition-colors hover:border-white/[0.14] hover:bg-[#181C28] hover:text-fg-1 md:flex"
          onclick={() => (paletteOpen = true)}
        >
          <Search class="size-3.5" />
          <span>Search</span>
          <kbd class="rounded border border-white/10 bg-white/[0.04] px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-3">⌘K</kbd>
        </Tooltip>
        {#if view === 'session'}
          <div class="flex items-center gap-0.5 rounded-xl border border-white/[0.06] bg-[#131620] p-0.5">
            {#each headerActions as action (action.id)}
              {@const HeaderIcon = resolveIcon(action.icon)}
              {@const actionActive = action.active?.() ?? false}
              <Tooltip
                label={action.label}
                pressed={actionActive}
                class="grid size-8 max-sm:size-11 shrink-0 place-items-center rounded-lg transition-colors {actionActive
                  ? 'bg-[#1E2334] text-[#FFB37A]'
                  : 'text-fg-4 hover:bg-[#1E2334] hover:text-fg-1'}"
                onclick={action.run}
              >
                <HeaderIcon class="size-4" />
              </Tooltip>
            {/each}
            {#if current}
              <Tooltip
                label="Toggle session panel"
                pressed={rightPanelOpen}
                class="grid size-8 max-sm:size-11 shrink-0 place-items-center rounded-lg transition-colors {rightPanelOpen
                  ? 'bg-[#1E2334] text-[#FFB37A]'
                  : 'text-fg-4 hover:bg-[#1E2334] hover:text-fg-1'}"
                onclick={toggleRightPanel}
              >
                <PanelRight class="size-4" />
              </Tooltip>
            {/if}
          </div>
          {#if current}
            <Tooltip
              label="Find in session"
              shortcut="⌘F"
              pressed={findOpen}
              class="ui-press grid size-8 max-sm:size-11 shrink-0 place-items-center rounded-lg transition-colors {findOpen
                ? 'bg-[#1E2334] text-[#FFB37A]'
                : 'text-fg-4 hover:bg-[#1E2334] hover:text-fg-1'}"
              onclick={() => (findOpen = !findOpen)}
            >
              <Search class="size-4" />
            </Tooltip>
          {/if}
        {/if}
        {#if activeProject && view !== 'project'}
          <div class={view === 'new' ? '' : 'lg:hidden'}>
            <SettingsMenu
              bind:open={settingsOpen}
              projectName={activeProject.name}
              active={view}
              onproject={() => void goto(projectPath(activeProject.id, 'general'))}
              onsettings={() => openView('settings')}
              oneditor={() => openProjectPanel(editorPanelId)}
              onissues={() => openProjectPanel(issuesPanelId)}
              onprompts={() => openView('prompts')}
              onskills={() => openView('skills')}
              onplugins={() => openView('plugins')}
              onstatus={() => openView('status')}
              onproviders={() => openView('providers')}
              onusage={() => openView('usage')}
              onpalette={() => (paletteOpen = true)}
              {editorDisabledReason}
              {issuesDisabledReason}
            />
          </div>
        {/if}
        </div>
      </div>
    </header>
    {#if view === 'session'}
      {#if current && findOpen}
        <SessionFind items={feed.items} onselect={jumpTo} onclose={() => (findOpen = false)} />
      {/if}
    {/if}

    {#if error}
      <div
        class="flex items-center gap-3 border-b border-status-failed px-4 py-2 text-[13px]"
        style="background:var(--tool-failed-tint);color:var(--failed-fg)"
        transition:slideDown
      >
        <span class="flex-1">{error}</span>
        <button class="text-[12px] underline" onclick={() => (error = '')}>Dismiss</button>
      </div>
    {/if}

    {#if view === 'settings'}
      <SettingsShell scope="global" tab="settings" project={activeProject} />
      <SettingsContent>
        <Settings
          {settings}
          {models}
          saving={settingsSaving}
          onsave={(next) => void saveSettings(next)}
        />
      </SettingsContent>
    {:else if view === 'providers'}
      <SettingsShell scope="global" tab="providers" project={activeProject} />
      <SettingsContent><Providers onmodels={(list) => (models = list)} /></SettingsContent>
    {:else if view === 'skills'}
      <PluginGate pluginId="plugin.skills" title="Skills are disabled" description="Enable plugin.skills in Plugins to view skills.">
        <Skills projectId={activeProject?.id ?? null}
          onopen={(name) => { if (activeProject) void goto(skillPath(activeProject.id, name)); }} />
      </PluginGate>
    {:else if view === 'skill' && activeProject}
      <PluginGate pluginId="plugin.skills" title="Skills are disabled" description="Enable plugin.skills in Plugins to view skills.">
        <SkillDetail name={decodeURIComponent(page.params.name ?? '')} bind:path={skillPathText}
          onback={() => openView('skills')} />
      </PluginGate>
    {:else if view === 'usage'}
      <SettingsShell scope="global" tab="usage" project={activeProject} />
      <SettingsContent>
        <PluginGate pluginId="plugin.usage" title="Usage is disabled" description="Enable plugin.usage in Plugins to view usage.">
          <Usage />
        </PluginGate>
      </SettingsContent>
    {:else if view === 'status'}
      <SettingsShell scope="global" tab="status" project={activeProject} />
      <SettingsContent>
        <PluginGate pluginId="plugin.status" title="Status is disabled" description="Enable plugin.status in Plugins to view status.">
          <Status />
        </PluginGate>
      </SettingsContent>
    {:else if view === 'plugins'}
      <SettingsShell scope="global" tab="plugins" project={activeProject} />
      <SettingsContent><Plugins /></SettingsContent>
    {:else if view === 'prompts'}
      <SettingsShell scope="global" tab="prompts" project={activeProject} />
      <SettingsContent><Prompts standalone /></SettingsContent>
    {:else if view === 'plugin'}
      {@render pluginView()}
    {:else if view === 'design' && activeProject}
      <FigcraftView
        project={activeProject}
        {sessions}
        currentSessionId={designSession}
        onbacktofeed={(sid) => window.location.assign(sessionPath(activeProject.id, sid))}
      />
    {:else if view === 'project' && activeProject}
      <ProjectPage
        project={activeProject}
        tab={projectTab}
        sessionCount={projectSessionCount}
        onupdate={(project) => {
          projects = projects.map((existing) => (existing.id === project.id ? project : existing));
        }}
        ondelete={deleteProject}
        onskillopen={(name) => void goto(skillPath(activeProject.id, name))}
        onopendesign={() => {
          // The design canvas owns its own window: the installed app has no URL bar to come back with.
          window.open(designPath(activeProject.id, selected ?? designSession), '_blank', 'noopener');
        }}
      >
        <SessionList
          {projects}
          projectId={activeProject.id}
          {sessions}
          {models}
          {statuses}
          {builds}
          hasMore={sessionsHasMore}
          loadingMore={sessionsLoadingMore}
          totalCount={sessionsTotal}
          onloadmore={loadMoreSessions}
          onfilterchange={handleSessionFilterChange}
          onselect={select}
          onrename={(session, title) => void renameSession(session, title)}
          ondelete={(session) => void deleteSession(session)}
        />
      </ProjectPage>
    {:else if loading}
      <div class="grid flex-1 place-items-center text-[13px] text-fg-3">Loading…</div>
    {:else if view === 'cache' && current}
      <PluginGate pluginId="plugin.cache" title="Prompt cache is disabled" description="Enable plugin.cache in Plugins to view prompt cache.">
        <CacheView sessionId={current.id} status={feed.status} />
      </PluginGate>
    {:else if view === 'spec' && current}
      <PluginGate pluginId="plugin.spec" title="Spec is disabled" description="Enable plugin.spec in Plugins to view spec progress.">
        <SpecView sessionId={current.id} />
      </PluginGate>

    {:else if view === 'new'}
      {#key scope}
        <DraftSession sessionId={`draft:${scope ?? ''}`} {models} project={scopeProject}
          bind:model={draftModel} onsubmit={sendDraft} />
      {/key}
    {:else if current}
      <SessionSplitPane
        bind:open={rightPanelOpen}
        bind:activeId={activeRightPanelId}
        panels={rightPanels}
        sessionId={current.id}
        projectId={current.projectId}
        projectName={projectOf?.name ?? activeProject?.name ?? ''}
        status={statuses[current.id] ?? 'idle'}
        {working}
        used={feed.usage?.used ?? null}
        {contextSize}
        breakdown={feed.usage?.breakdown ?? null}
        oncache={openCache}
        onreload={(id) => { void reloadPlugin(id).catch((cause) => fail(cause)); }}
        onaddcontext={addComposerContext}
        onremovecontext={removeComposerContext}
        onnavigate={(next) => { void goto(viewPath(current.projectId, next)); }}
        onproject={() => { void goto(projectPath(current.projectId, 'general')); }}
        onnew={() => { void goto(newPath(current.projectId)); }}
        onpalette={() => { paletteOpen = true; }}
        registerback={setRightPanelBack}
      >
        <Feed {feed} projectId={current.projectId} sessionId={current.id} {liveThinking} {hasMore} {loadingMore} {findJump} onloadmore={loadEarlier} />
        {#key selected}
          {#if isOneShot(current.reviewerRole)}
            <p class="px-4 pb-3 text-center text-[12px] text-fg-3">One-shot Goldfish: ask the main Session for follow-up.</p>
          {:else}
          <Composer
            sessionId={selected ?? ''}
            working={working}
            contextUsed={feed.usage?.used ?? null}
            {contextSize}
            model={currentModel?.label ?? current.model}
            modelId={current.model}
            {models}
            effort={current.thoughtLevel ?? ''}
            providerIcon={currentModel ? modelIconId(currentModel) : ''}
            imageInput={currentModel?.image_input ?? false}
            contextChips={contextChips}
            composerActions={composerActions}
            onRemoveContextChip={removeComposerContext}
            onRestoreContextChips={restoreComposerContext}
            onClearContextChips={clearComposerContext}
            ondetails={(tab) => { detailsTab = tab; detailsOpen = true; }}
            onselectmodel={applyModel}
            onsubmit={sendPrompt}
            oncancel={cancel}
          />
          {/if}
          <SessionDialog bind:open={detailsOpen} bind:tab={detailsTab} {models}
            model={current.model} thoughtLevel={current.thoughtLevel ?? ''}
            used={feed.usage?.used ?? null} size={contextSize} breakdown={feed.usage?.breakdown ?? null}
            disabled={working} onapply={applyModel} oncache={openCache} sessionId={selected ?? ''} />
        {/key}
      </SessionSplitPane>
    {:else}
      <div class="grid flex-1 place-items-center">
        <div class="flex flex-col items-center gap-3 text-center">
          <p class="text-[13px] text-fg-3">No Session selected. Create one to start.</p>
          <button class="btn btn-pri" onclick={startSession}>New session</button>
        </div>
      </div>
    {/if}
  </main>
</div>

{@render children()}

<NewSessionDialog
  bind:open={newOpen}
  projects={listed}
  newProject={newProject}
  {models}
  defaultModel={settings.default_model}
  oncreate={createSession}
  onclone={cloneProject}
/>

<CommandPalette
  open={paletteOpen}
  commands={paletteCommands}
  sessions={paletteSessions}
  onclose={() => (paletteOpen = false)}
  onsession={(session) => select(session.id)}
/>

<Toast />

