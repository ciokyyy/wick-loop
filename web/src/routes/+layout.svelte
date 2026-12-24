<script lang="ts">
  import { blockOutgoingLayer, fadeAt, restoreIncomingLayer, slideDown, viewSwap } from '$lib/motion';
  import '../app.css';
  import { afterNavigate, beforeNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import { onMount, untrack } from 'svelte';
  import { api } from '$lib/api';
  import type {
    Project,
    Session,
    Settings as SettingsDto
  } from '$lib/api/types';
  import Tooltip from '$lib/components/ui/tooltip.svelte';
  import Toast from '$lib/components/ui/toast.svelte';
  import { registerWorker, reportVisible, unlockSound } from '$lib/notify';
  import { toast } from '$lib/toast';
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
  import { pluginStore, reloadPlugin } from '$lib/plugins/store.svelte';
  import PluginMount from '$lib/components/PluginMount.svelte';
  import PluginGate from '$lib/components/PluginGate.svelte';
  import { syncExternalPluginSlots, syncProjectCommands } from '$lib/plugins/builtins';
  import { resolveSlot, addComposerContext, removeComposerContext, clearComposerContext, restoreComposerContext, composerContextChips, clearPluginComposerContext } from '$lib/plugins/slots.svelte';
  import { resolveIcon } from '$lib/plugins/types';
  import ProjectBar from '$lib/components/ProjectBar.svelte';
  import SessionList from '$lib/components/SessionList.svelte';
  import FigcraftView from '$lib/components/FigcraftView.svelte';
  import Sidebar from '$lib/components/Sidebar.svelte';
  import CommandPalette from '$lib/components/CommandPalette.svelte';
  import SettingsMenu from '$lib/components/SettingsMenu.svelte';
  import SettingsShell from '$lib/components/SettingsShell.svelte';
  import SettingsContent from '$lib/components/SettingsContent.svelte';
  import ProjectPage from '$lib/components/ProjectPage.svelte';
  import SessionMenu from '$lib/components/SessionMenu.svelte';
  import AppShell from '$lib/components/AppShell.svelte';
  import CustomAppRail from '$lib/components/CustomAppRail.svelte';
  import EmptyState from '$lib/components/EmptyState.svelte';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import QuotaLine from '$lib/components/QuotaLine.svelte';
  import { quotaProvider } from '$lib/models';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import PanelRight from '@lucide/svelte/icons/panel-right';
  import Search from '@lucide/svelte/icons/search';
  import { sessionRuntime } from '$lib/sessionRuntime.svelte';
  import { appsStore, loadAppSessions, addAppSession, updateAppSession, refreshApps } from '$lib/apps/store.svelte';
  import { chosenWindow, contextPct } from '$lib/contextMeter';
  import { cancel, sendDraft, sendPrompt, takePendingDraftPrompt, type PendingDraftPrompt } from '$lib/sessionSend.svelte';
  import { modelIconId } from '$lib/brands';
  import { afterProjectDelete, afterSessionDeletePath, appPath, appRedirectPath, appSessionPath, appSettingsPath, cachePath, chosenDraftModel, designPath, newPath, newSessionProjects, projectPath, projectSwitchPath, projectTabOf, projectTabRedirect, sessionPath, skillPath, specPath, viewDepth, viewOf, viewPath, type Page, type View } from '$lib/route';
  import { setNavRuntime } from '$lib/nav';
  import { registerWickDesignSystem } from '$lib/design-system';

  if (typeof window !== 'undefined') registerWickDesignSystem();

  let { children } = $props();
  let skillPathText = $state('');
  let detailsOpen = $state(false);
  let detailsTab = $state<'model' | 'context'>('model');
  let sidebarOpen = $state(true);
  let autoCollapsedOpen = $state(false);
  let paletteOpen = $state(false);
  let findOpen = $state(false);
  let findToggleEl = $state<HTMLElement | null>(null);
  let findJump = $state<{ id: string; n: number } | null>(null);
  let jumpSeq = 0;
  let newOpen = $state(false);
  let newProject = $state(false);
  let draftModel = $state('');
  let draftProject: string | null = null;
  let draftSeed = $state<string | null>(null);
  let settingsSaving = $state(false);
  let rightPanelOpen = $state(false);
  let settingsOpen = $state(false);
  let headerHeight = $state(0);
  let activeRightPanelId = $state<string | null>(null);
  let mainEl = $state<HTMLElement | null>(null);
  let rightPanelBack: (() => void) | null = null;
  let seenEnabledPlugins = new Set<string>();
  let navIndex = 0;
  let viewDirection = $state<1 | -1>(1);
  const view = $derived<View>(viewOf(page.route.id));
  const selected = $derived(page.params.session ?? null);
  const designSession = $derived(view === 'design' ? page.url.searchParams.get('session') : null);
  const current = $derived(sessionRuntime.sessions.find((session) => session.id === selected) ?? (sessionRuntime.selectedSession?.id === selected ? sessionRuntime.selectedSession : null));
  const scope = $derived(page.params.project ?? null);
  const listed = $derived(newSessionProjects(scope, sessionRuntime.projects));
  const projectTab = $derived(projectTabOf(page.params.tab));
  const navKey = $derived(view === 'project' ? 'project' : view);
  const viewKey = $derived(navKey);
  const appView = $derived(view === 'app' || view === 'appSession' || view === 'appSettings');
  const appPluginId = $derived(appView ? page.params.pluginId ?? null : null);
  const appPlugin = $derived(appPluginId ? pluginStore.plugins.find((plugin) => plugin.id === appPluginId) ?? null : null);
  const appProject = $derived(
    appPluginId
      ? appsStore.apps.find((app) => app.appPluginId === appPluginId || app.id === appPlugin?.appProjectId) ?? null
      : null
  );
  const appManifest = $derived(appPlugin?.manifest?.app ?? null);
  const appLayout = $derived(appManifest?.layout === 'custom' ? 'custom' : 'default');
  const appTitle = $derived(appManifest?.title ?? appProject?.name ?? appPluginId ?? 'App');
  const appMountEntry = $derived(appManifest?.entry ?? null);
  const appMountCss = $derived.by(() => {
    const ui = appPlugin?.manifest?.ui as { css?: string | null } | null | undefined;
    return ui?.css ?? null;
  });
  const appSettingsTab = $derived(projectTab === 'sessions' ? 'general' : projectTab);
  const appSessions = $derived<Session[]>(appProject ? appsStore.sessions[appProject.id] ?? [] : []);
  const appCurrent = $derived(view === 'appSession' ? appSessions.find((session) => session.id === selected) ?? null : null);
  const sessionCurrent = $derived(appView ? appCurrent : current);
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
  const rightPanels = $derived(sessionRuntime.pluginsReady ? resolveSlot('session.rightPanel') : []);
  const composerActions = $derived(sessionRuntime.pluginsReady ? resolveSlot('session.composer.actions') : []);
  const headerActions = $derived(sessionRuntime.pluginsReady ? resolveSlot('session.header.actions') : []);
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

  function navigationDirection(navigation: {
    type: string;
    delta?: number | null;
    from?: { route?: { id: string | null } } | null;
    to?: { route?: { id: string | null } } | null;
  }): 1 | -1 {
    const fromView = navigation.from?.route?.id ? viewOf(navigation.from.route.id) : null;
    const toView = viewOf(navigation.to?.route?.id ?? page.route.id);
    if (navigation.type === 'popstate' && fromView) {
      const state = window.history.state as { navIndex?: number } | null;
      if (typeof state?.navIndex === 'number' && state.navIndex !== navIndex) return state.navIndex < navIndex ? -1 : 1;
    }
    if (fromView) {
      const depthDelta = viewDepth(toView) - viewDepth(fromView);
      if (depthDelta !== 0) return depthDelta < 0 ? -1 : 1;
    }
    if (navigation.type === 'popstate' && (navigation.delta ?? 0) < 0) return -1;
    return 1;
  }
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
    viewDirection = navigationDirection(navigation);
  });
  afterNavigate((navigation) => {
    const fromView = navigation.from?.route.id ? viewOf(navigation.from.route.id) : null;
    const state = window.history.state as { navIndex?: number } | null;
    const existing = typeof state?.navIndex === 'number' ? state.navIndex : null;
    let nextIndex: number;
    if (navigation.type === 'popstate' && fromView) {
      nextIndex = existing ?? Math.max(0, navIndex + (navigation.delta ?? 0));
    } else if (fromView) {
      nextIndex = navIndex + 1;
    } else {
      nextIndex = existing ?? 0;
    }
    viewDirection = navigationDirection(navigation);
    navIndex = nextIndex;
    window.history.replaceState({ ...(state ?? {}), navIndex }, '');
  });
  const projectOf = $derived(sessionRuntime.projects.find((project) => project.id === current?.projectId) ?? null);
  const scopeProject = $derived(sessionRuntime.projects.find((project) => project.id === scope) ?? null);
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
  let appsGeneration = -1;
  $effect(() => {
    if (!pluginStore.loaded) return;
    const generation = pluginStore.generation;
    if (generation === appsGeneration) return;
    appsGeneration = generation;
    void refreshApps();
  });
  $effect(() => {
    if (appView || !scope) return;
    const pathname = page.url.pathname;
    const stored = appsStore.apps.find((app) => app.id === scope);
    const plugin = pluginStore.plugins.find((item) => item.appProjectId === scope || (stored && item.id === stored.appPluginId));
    if (!plugin) return;
    const target = appRedirectPath(plugin.id, scope, pathname);
    if (target !== pathname) void goto(target, { replaceState: true });
  });
  $effect(() => {
    if (!appView || !appProject) return;
    void loadAppSessions(appProject.id).catch((cause) => sessionRuntime.fail(cause));
  });
  $effect(() => {
    const enabled = new Set(pluginStore.plugins.filter((plugin) => plugin.enabled).map((plugin) => plugin.id));
    for (const id of seenEnabledPlugins) {
      if (!enabled.has(id)) clearPluginComposerContext(id);
    }
    seenEnabledPlugins = enabled;
  });
  $effect(() => {
    return sessionRuntime.syncBuildPolling();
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
  const rememberedProject = $derived(sessionRuntime.projects.find((project) => project.id === lastProject) ?? null);
  const activeProject = $derived(scopeProject ?? projectOf ?? rememberedProject ?? sessionRuntime.projects[0] ?? null);
  const settingsSession = $derived.by(() => {
    if (current && activeProject && current.projectId === activeProject.id) return current;
    if (!activeProject) return null;
    return [...sessionRuntime.sessions]
      .filter((session) => session.projectId === activeProject.id)
      .sort((a, b) => b.updatedAt - a.updatedAt)[0] ?? null;
  });
  const editorPanelId = $derived(rightPanels.find((panel) => panel.externalPluginId === 'wickslate')?.id ?? null);
  const docsPanelId = $derived(rightPanels.find((panel) => panel.id === 'docs')?.id ?? null);
  const editorDisabledReason = $derived(!settingsSession ? 'No session yet' : !editorPanelId ? 'Editor is unavailable' : '');
  const docsDisabledReason = $derived(!settingsSession ? 'No session yet' : !docsPanelId ? 'Docs is unavailable' : '');
  const draftOf = $derived(sessionRuntime.models.find((model) => model.id === draftModel) ?? null);
  const working = $derived(sessionRuntime.feed.status === 'working');
  const currentModel = $derived(sessionRuntime.models.find((model) => model.id === sessionCurrent?.model) ?? null);
  const liveThinking = $derived(currentModel?.source !== 'agy' && currentModel?.source !== 'claude');
  const contextSize = $derived(chosenWindow(currentModel?.context_window, sessionRuntime.feed.usage?.window));
  const contextPctValue = $derived(
    sessionRuntime.feed.usage?.used != null ? contextPct({ used: sessionRuntime.feed.usage.used, size: contextSize }) : null
  );
  const workspaceSkeleton = $derived(
    sessionRuntime.loading &&
      !['settings', 'providers', 'skills', 'usage', 'status', 'plugins', 'prompts', 'plugin'].includes(view) &&
      !(view === 'skill' && activeProject) &&
      !(view === 'design' && activeProject) &&
      !(view === 'project' && activeProject)
  );
  $effect(() => {
    const project = activeProject;
    if (view !== 'project' || !project) return;
    sessionRuntime.loadProjectSessionCount(project.id);
  });

  $effect(() => {
    const projectId = activeProject?.id ?? null;
    sessionRuntime.activeProjectId = projectId;
    if (sessionRuntime.loading || !projectId || projectId === sessionRuntime.sessionsProjectId) return;
    void sessionRuntime.loadProjectSessions(projectId);
  });

  onMount(() => {
    document.getElementById('wick-boot')?.remove();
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
      if (document.visibilityState === 'visible') sessionRuntime.flushVisible();
    };
    void sessionRuntime.boot({
      scope,
      lastProject,
      view,
      wantedSession: page.params.session,
      onRedirect: (path) => goto(path, { replaceState: true })
    });
    sessionRuntime.openStatusStream();
    void registerWorker();
    window.addEventListener('pointerdown', unlockSound, { once: true });
    window.addEventListener('keydown', keys);
    document.addEventListener('visibilitychange', flushVisible);
    window.addEventListener('focus', flushVisible);
    return () => {
      setNavRuntime(null);
      sessionRuntime.reset();
      window.removeEventListener('pointerdown', unlockSound);
      window.removeEventListener('keydown', keys);
      document.removeEventListener('visibilitychange', flushVisible);
      window.removeEventListener('focus', flushVisible);
    };

  });
  function select(id: string) {
    const pick = sessionRuntime.sessions.find((session) => session.id === id);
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
    if (!sessionCurrent) return;
    detailsOpen = false;
    void goto(cachePath(sessionCurrent.projectId, sessionCurrent.id));
  }
  $effect(() => {
    reportVisible(selected);
    return () => reportVisible(null);
  });

  $effect(() => {
    const id = selected;
    findOpen = false;
    findJump = null;
    const cleanup = untrack(() => sessionRuntime.syncSelectedStream(id));
    const pending = id ? untrack(() => takePendingDraftPrompt(id)) : null;
    if (pending) {
      untrack(() => {
        void sendPrompt(pending.text, [], {
          async: true,
          prepared: { images: pending.images, documents: pending.documents },
          voice: pending.voice
        }).catch((cause) => restoreFailedDraft(pending, cause));
      });
    }
    return cleanup;
  });
  $effect(() => {
    if (!appView) sessionRuntime.ensureSelectedSession(selected);
  });

  function jumpTo(id: string) {
    findJump = { id, n: ++jumpSeq };
  }

  function startSession() {
    if (activeProject) return void goto(newPath(activeProject.id));
    newProject = true;
    newOpen = true;
  }
  async function startAppSession() {
    if (!appProject || !appPluginId) return;
    try {
      const created = await api.createSession(appProject.id, undefined, sessionRuntime.settings.default_model);
      addAppSession(appProject.id, created);
      await goto(appSessionPath(appPluginId, created.id));
    } catch (cause) {
      sessionRuntime.fail(cause);
    }
  }
  function selectAppSession(id: string) {
    if (appPluginId) void goto(appSessionPath(appPluginId, id));
  }
  setNavRuntime({
    get sidebarOpen() { return sidebarOpen; },
    get pluginsReady() { return sessionRuntime.pluginsReady; },
    get current() { return current; },
    get activeProjectId() { return activeProject?.id ?? null; },
    get activeProjectName() { return activeProject?.name ?? ''; },
    startSession,
    toggleSidebar,
    openView,
    openCache,
    navigate: (href) => void goto(href),
    openDesign: () => { if (activeProject) void goto(designPath(activeProject.id, current?.id ?? designSession)); },
    openProjectSettings: () => { if (activeProject) void goto(projectPath(activeProject.id, 'general')); }
  });
  $effect(() => syncProjectCommands(sessionRuntime.projects, activeProject?.id ?? null));
  $effect(() => {
    if (view !== 'new' || !sessionRuntime.models.length || draftProject === scope) return;
    draftProject = scope;
    draftModel = chosenDraftModel(sessionRuntime.models, sessionRuntime.settings.default_model);
  });

  function restoreFailedDraft(pending: PendingDraftPrompt, cause: unknown) {
    try {
      localStorage.setItem(`wick-loop:draft:${pending.sessionId}`, pending.text);
      if (pending.voice) localStorage.setItem(`wick-loop:draft-voice:${pending.sessionId}`, '1');
      else localStorage.removeItem(`wick-loop:draft-voice:${pending.sessionId}`);
    } catch {}
    draftSeed = pending.text;
    toast.error(cause instanceof Error ? cause.message : String(cause));
  }

  const submitDraft = (text: string, files: File[], thoughtLevel: string, voice = false) =>
    sendDraft({ projectId: activeProject?.id, model: draftModel, text, files, thoughtLevel, voice, go: goto });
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
      sessionRuntime.projects = [...sessionRuntime.projects, project];
      projectId = project.id;
    }
    if (!projectId) throw new Error('Choose a Project or enter a path.');
    await goto(newPath(projectId));
  }

  async function cloneProject(repo: string, location: string) {
    const project = await api.cloneProject(repo, location);
    sessionRuntime.projects = [...sessionRuntime.projects, project];
    await goto(newPath(project.id));
  }

  function selectProject(id: string) {
    void goto(projectSwitchPath(id, sessionRuntime.sessions, view, projectTab));
  }
  async function renameSession(session: Session, title: string) {
    if (title === session.title) return;
    try {
      const updated = await api.updateSession(session.id, { title });
      sessionRuntime.sessions = sessionRuntime.sessions.map((item) => (item.id === session.id ? updated : item));
    } catch (cause) {
      sessionRuntime.fail(cause);
    }
  }

  async function deleteSession(session: Session) {
    try {
      await api.deleteSession(session.id);
      sessionRuntime.sessions = sessionRuntime.sessions.filter((item) => item.id !== session.id);
      const nextPath = afterSessionDeletePath(sessionRuntime.sessions, session.id, selected, session.projectId);
      if (nextPath) await goto(nextPath);
    } catch (cause) {
      sessionRuntime.fail(cause);
    }
  }

  async function deleteProject(project: Project) {
    await api.deleteProject(project.id);
    sessionRuntime.projects = sessionRuntime.projects.filter((existing) => existing.id !== project.id);
    sessionRuntime.sessions = sessionRuntime.sessions.filter((session) => session.projectId !== project.id);
    await goto(afterProjectDelete(sessionRuntime.projects));
  }

  async function applyModel(input: { model: string; thoughtLevel: string }) {
    if (!selected) throw new Error('Select a Session first.');
    const updated = await api.updateSession(selected, input);
    sessionRuntime.sessions = sessionRuntime.sessions.map((item) => (item.id === updated.id ? updated : item));
    if (appView && appProject) updateAppSession(appProject.id, updated);
  }

  async function saveSettings(next: SettingsDto) {
    const previous = sessionRuntime.settings;
    sessionRuntime.settings = next;
    settingsSaving = true;
    try {
      sessionRuntime.settings = await api.updateSettings(next);
    } catch (cause) {
      sessionRuntime.settings = previous;
      sessionRuntime.fail(cause);
    } finally {
      settingsSaving = false;
    }
  }

  const heading = $derived(
    appView ? appTitle
    : view === 'new' ? 'New session'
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
  const paletteSessions = $derived(
    sessionRuntime.sessions
      .filter((session) => !activeProject || session.projectId === activeProject.id)
      .sort((a, b) => b.updatedAt - a.updatedAt)
      .slice(0, 120)
  );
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
<div class="grid flex-1 place-items-center p-4">
      <EmptyState icon={Puzzle} title="Plugin has no UI entry." description="This plugin does not provide a UI entry to show here." />
    </div>
  {:else}
<div class="grid flex-1 place-items-center p-4" role="status">
      <div class="flex items-center gap-2 text-[13px] text-fg-3">
        <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
        <span>Loading plugin…</span>
      </div>
    </div>
  {/if}
{/snippet}
{#snippet sessionPane()}
  <SessionSplitPane
    bind:open={rightPanelOpen}
    bind:activeId={activeRightPanelId}
    panels={rightPanels}
    sessionId={sessionCurrent?.id ?? ''}
    projectId={sessionCurrent?.projectId ?? ''}
    projectName={projectOf?.name ?? appProject?.name ?? activeProject?.name ?? ''}
    status={sessionCurrent ? (appView ? appsStore.statuses[sessionCurrent.id] : sessionRuntime.statuses[sessionCurrent.id]) ?? 'idle' : 'idle'}
    used={sessionRuntime.feed.usage?.used ?? null}
    {contextSize}
    breakdown={sessionRuntime.feed.usage?.breakdown ?? null}
    provider={quotaProvider(currentModel)}
    {working}
    oncache={openCache}
    onreload={(id) => { void reloadPlugin(id).catch((cause) => sessionRuntime.fail(cause)); }}
    onaddcontext={addComposerContext}
    onremovecontext={removeComposerContext}
    onnavigate={(next) => { if (sessionCurrent) void goto(viewPath(sessionCurrent.projectId, next)); }}
    onproject={() => { if (sessionCurrent) void goto(projectPath(sessionCurrent.projectId, 'general')); }}
    onnew={() => { if (sessionCurrent) void goto(newPath(sessionCurrent.projectId)); }}
    onpalette={() => { paletteOpen = true; }}
    registerback={setRightPanelBack}
  >
    <Feed feed={sessionRuntime.feed} projectId={sessionCurrent?.projectId ?? ''} sessionId={sessionCurrent?.id ?? ''} hydrating={sessionRuntime.hydrating} {liveThinking} hasMore={sessionRuntime.hasMore} loadingMore={sessionRuntime.loadingMore} {findJump} onloadmore={sessionRuntime.loadEarlier} />
    {#key selected}
      {#if isOneShot(sessionCurrent?.reviewerRole)}
        <p class="px-4 pb-3 text-center text-[12px] text-fg-3">One-shot Goldfish: ask the main Session for follow-up.</p>
      {:else}
      <Composer
        sessionId={selected ?? ''}
        bind:seed={draftSeed}
        working={working}
        contextUsed={sessionRuntime.feed.usage?.used ?? null}
        contextSize={contextSize}
        model={currentModel?.label ?? sessionCurrent?.model ?? ''}
        modelId={sessionCurrent?.model ?? ''}
        models={sessionRuntime.models}
        effort={sessionCurrent?.thoughtLevel ?? ''}
        providerIcon={currentModel ? modelIconId(currentModel) : ''}
        imageInput={currentModel?.image_input ?? false}
        contextChips={contextChips}
        composerActions={composerActions}
        onRemoveContextChip={removeComposerContext}
        onRestoreContextChips={restoreComposerContext}
        onClearContextChips={clearComposerContext}
        ondetails={(tab) => { detailsTab = tab; detailsOpen = true; }}
        onselectmodel={applyModel}
        onsubmit={(text, files, voice) => sendPrompt(text, files, { voice })}
        oncancel={cancel}
      />
      {/if}
    {/key}
  </SessionSplitPane>
{/snippet}

{#snippet appPluginMount()}
  {#if appMountEntry}
    <PluginMount
      pluginId={appPluginId ?? ''}
      entry={appMountEntry}
      css={appMountCss}
      generation={appPlugin?.generation ?? 0}
      hostApiOptions={{ session: { id: selected, projectId: appProject?.id ?? null }, appProjectId: appProject?.id ?? null, navigate: (target: string) => goto(target) }}
      fill
      onReload={() => { if (appPluginId) void reloadPlugin(appPluginId).catch((cause) => console.warn('Plugin reload failed', cause)); }}
    />
  {:else if appPlugin}
<div class="grid flex-1 place-items-center p-4">
      <EmptyState icon={Puzzle} title="App has no UI entry." description="This app does not provide a UI entry to show here." />
    </div>
  {:else}
<div class="grid flex-1 place-items-center p-4" role="status">
      <div class="flex items-center gap-2 text-[13px] text-fg-3">
        <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
        <span>Loading app…</span>
      </div>
    </div>
  {/if}
{/snippet}
{#snippet appSettingsPage(project: Project)}
  <ProjectPage project={project} tab={appSettingsTab} backHref={appPath(appPluginId ?? '')} backLabel={appTitle} hrefBase={`${appPath(appPluginId ?? '')}/settings`} onupdate={(updated) => { appsStore.apps = appsStore.apps.map((existing) => (existing.id === updated.id ? updated : existing)); }} />
{/snippet}
{#if appView && appPluginId}
  {#if appProject}
    {#if appLayout === 'custom'}
      <CustomAppRail pluginId={appPluginId} appTitle={appTitle} onpalette={() => (paletteOpen = true)}>
        {#if view === 'appSettings'}
          {@render appSettingsPage(appProject)}
        {:else}
          {@render appPluginMount()}
        {/if}
      </CustomAppRail>
    {:else}
      <AppShell project={appProject} plugin={appPlugin} view={view as 'app' | 'appSession' | 'appSettings'} session={appCurrent} sessions={appSessions} statuses={appsStore.statuses} onselect={selectAppSession} onnew={() => void startAppSession()} onpanel={toggleRightPanel}>
        {#if view === 'appSettings'}
          {@render appSettingsPage(appProject)}
        {:else if view === 'appSession' && sessionCurrent}
          {@render sessionPane()}
        {:else if view === 'appSession'}
<div class="grid flex-1 place-items-center p-4" role="status">
          <div class="flex items-center gap-2 text-[13px] text-fg-3">
            <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
            <span>Loading session…</span>
          </div>
        </div>
        {:else}
          {@render appPluginMount()}
        {/if}
      </AppShell>
    {/if}
  {:else if appsStore.error}
    <div class="grid h-[100dvh] place-items-center bg-surface-0 p-4 text-center text-[13px] text-fg-3">
      <div class="flex flex-col items-center gap-3">
        <p>Could not load Apps: {appsStore.error}</p>
        <a class="btn btn-pri" href="/">Back to Wick</a>
      </div>
    </div>
  {:else if appsStore.loaded}
    <div class="grid h-[100dvh] place-items-center bg-surface-0 p-4 text-center text-[13px] text-fg-3">
      <div class="flex flex-col items-center gap-3">
        <p>This App is not available.</p>
        <a class="btn btn-pri" href="/">Back to Wick</a>
      </div>
    </div>
  {:else}
<div class="grid h-[100dvh] place-items-center bg-surface-0 p-4 text-[13px] text-fg-3" role="status">
      <div class="flex items-center gap-2">
        <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
        <span>Loading app…</span>
      </div>
    </div>
  {/if}
{:else}
<div class="flex h-[100dvh] min-h-[100dvh] overflow-x-clip">
  {#if view !== 'design'}
    <Sidebar
      collapsed={sidebarCollapsed}
      {mainEl}
      ready={sessionRuntime.pluginsReady}
      projects={sessionRuntime.projects}
      projectId={activeProject?.id ?? null}
      active={navKey}
      onselectproject={selectProject}
      onnew={startSession}
      onnewproject={() => {
        newProject = true;
        newOpen = true;
      }}
      oncollapse={toggleSidebar}
      onsearch={() => (paletteOpen = true)}
    >
      <SessionList
        compact
        projects={sessionRuntime.projects}
        projectId={activeProject?.id ?? null}
        selectedId={selected}
        models={sessionRuntime.models}
        sessions={sessionRuntime.sessions}
        statuses={sessionRuntime.statuses}
        builds={sessionRuntime.builds}
        hasMore={sessionRuntime.sessionsHasMore}
        loadingMore={sessionRuntime.sessionsLoadingMore}
        loading={sessionRuntime.loading}
        totalCount={sessionRuntime.sessionsTotal}
        onloadmore={sessionRuntime.loadMoreSessions}
        onfilterchange={sessionRuntime.handleSessionFilterChange}
        onselect={select}
        onrename={(session, title) => void renameSession(session, title)}
        ondelete={(session) => void deleteSession(session)}
        onnew={startSession}
        onpalette={() => (paletteOpen = true)}
      />
    </Sidebar>
  {/if}
  <main bind:this={mainEl} class="flex min-w-0 flex-1 flex-col safe-pl safe-pr">
    <header bind:offsetHeight={headerHeight} class="flex min-h-[54px] shrink-0 items-center gap-2.5 border-b border-white/[0.07] bg-surface-0/90 px-3.5 safe-pt backdrop-blur-xl">
      {#if view === 'project' && activeProject}
        <ProjectBar
          projects={sessionRuntime.projects}
          sessions={sessionRuntime.sessions}
          statuses={sessionRuntime.statuses}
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
          ondocs={() => openProjectPanel(docsPanelId)}
          onprompts={() => openView('prompts')}
          onskills={() => openView('skills')}
          onplugins={() => openView('plugins')}
          onstatus={() => openView('status')}
          onproviders={() => openView('providers')}
          onusage={() => openView('usage')}
          {editorDisabledReason}
          {docsDisabledReason}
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
        <SessionMenu session={current} project={projectOf} baseUrl={sessionRuntime.settings.base_url}>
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
                class="inline-flex min-w-0 items-center gap-1.5 font-mono text-[10px] font-medium tracking-[0.02em] text-accent-local-fg sm:hidden"
                aria-label="Open context details"
                title="Context usage"
                onpointerdown={(event) => event.stopPropagation()}
                onclick={(event) => { event.stopPropagation(); detailsTab = 'context'; detailsOpen = true; }}
              >
                <span class="size-1.5 shrink-0 rounded-full bg-brand shadow-[0_0_8px_rgba(235,83,36,0.8)]" aria-hidden="true"></span>
<span class="truncate">{projectOf.name}{contextPctValue != null ? ` · ${contextPctValue}% ctx` : ''}</span>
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
              ? 'border-brand/35 bg-surface-3 text-accent-local-fg'
              : 'border-white/[0.08] bg-surface-input text-fg-4'}"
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
          class="ui-press hidden h-8 shrink-0 items-center gap-2 rounded-xl border border-white/[0.08] bg-surface-input px-2.5 text-[12px] text-fg-3 transition-colors hover:border-white/[0.14] hover:bg-surface-raised hover:text-fg-1 md:flex"
          onclick={() => (paletteOpen = true)}
        >
          <Search class="size-3.5" />
          <span>Search</span>
          <kbd class="rounded border border-white/10 bg-white/[0.04] px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-3">⌘K</kbd>
        </Tooltip>
        {#if view === 'session'}
          <div class="flex items-center gap-0.5 rounded-xl border border-white/[0.06] bg-surface-input p-0.5">
            {#each headerActions as action (action.id)}
              {@const HeaderIcon = resolveIcon(action.icon)}
              {@const actionActive = action.active?.() ?? false}
              <Tooltip
                label={action.label}
                pressed={actionActive}
                class="grid size-8 max-sm:size-11 shrink-0 place-items-center rounded-lg transition-colors {actionActive
                  ? 'bg-surface-3 text-accent-local-fg'
                  : 'text-fg-4 hover:bg-surface-3 hover:text-fg-1'}"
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
                  ? 'bg-surface-3 text-accent-local-fg'
                  : 'text-fg-4 hover:bg-surface-3 hover:text-fg-1'}"
                onclick={toggleRightPanel}
              >
                <PanelRight class="size-4" />
              </Tooltip>
            {/if}
          </div>
          {#if current}
            <div class="contents" bind:this={findToggleEl}>
            <Tooltip
              label="Find in session"
              shortcut="⌘F"
              pressed={findOpen}
              class="ui-press grid size-8 max-sm:size-11 shrink-0 place-items-center rounded-lg transition-colors {findOpen
                ? 'bg-surface-3 text-accent-local-fg'
                : 'text-fg-4 hover:bg-surface-3 hover:text-fg-1'}"
              onclick={() => (findOpen = !findOpen)}
            >
              <Search class="size-4" />
            </Tooltip>
            </div>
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
              ondocs={() => openProjectPanel(docsPanelId)}
              onprompts={() => openView('prompts')}
              onskills={() => openView('skills')}
              onplugins={() => openView('plugins')}
              onstatus={() => openView('status')}
              onproviders={() => openView('providers')}
              onusage={() => openView('usage')}
              onpalette={() => (paletteOpen = true)}
              {editorDisabledReason}
              {docsDisabledReason}
            />
          </div>
        {/if}
        </div>
      </div>
    </header>

    {#if sessionRuntime.error}
      <div
        class="flex items-center gap-3 border-b border-status-failed px-4 py-2 text-[13px]"
        style="background:var(--tool-failed-tint);color:var(--failed-fg)"
        transition:slideDown
      >
        <span class="flex-1">{sessionRuntime.error}</span>
        <button class="text-[12px] underline" onclick={() => (sessionRuntime.error = '')}>Dismiss</button>
      </div>
    {/if}

    <div class="ui-mobile-stage grid min-h-0 min-w-0 flex-1">
      {#if workspaceSkeleton}
        <div class="col-start-1 row-start-1 mx-auto flex w-full max-w-[720px] flex-1 flex-col gap-3 px-3.5 py-3 sm:px-6" role="status" aria-label="Loading workspace">
          <span class="skeleton-shimmer h-9 w-full rounded-full"></span>
          <span class="skeleton-shimmer h-8 w-full rounded-full"></span>
          {#each [0, 1, 2, 3, 4] as _}
            <div class="flex min-h-[58px] items-center gap-3 rounded-xl border border-white/[0.08] bg-surface-card/70 px-3 py-3">
              <span class="skeleton-shimmer h-3 w-3 shrink-0 rounded-full"></span>
              <div class="grid min-w-0 flex-1 gap-1.5">
                <span class="skeleton-shimmer h-3.5 w-40 max-w-full rounded"></span>
                <span class="skeleton-shimmer h-3 w-24 rounded"></span>
              </div>
            </div>
          {/each}
          <span class="sr-only">Loading workspace…</span>
        </div>
      {:else}
      {#key viewKey}
        <div
          class="col-start-1 row-start-1 flex min-h-0 min-w-0 flex-1 flex-col"
          in:viewSwap|global={{ axis: 'x', direction: viewDirection, step: 'standard' }}
          out:fadeAt|global={{ step: 'exit' }}
          onoutrostart={blockOutgoingLayer}
          onintrostart={restoreIncomingLayer}
        >
    {#if view === 'settings'}
      <SettingsShell scope="global" tab="settings" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}>
        <Settings
          settings={sessionRuntime.settings}
          models={sessionRuntime.models}
          saving={settingsSaving}
          onsave={(next) => void saveSettings(next)}
        />
      </SettingsContent>
    {:else if view === 'providers'}
      <SettingsShell scope="global" tab="providers" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}><Providers onmodels={(list) => (sessionRuntime.models = list)} /></SettingsContent>
    {:else if view === 'skills'}
      <div data-testid="skills-scroll" class="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto">
        <PluginGate pluginId="plugin.skills" title="Skills are disabled" description="Enable plugin.skills in Plugins to view skills.">
          <Skills projectId={activeProject?.id ?? null}
            onopen={(name) => { if (activeProject) void goto(skillPath(activeProject.id, name)); }} />
        </PluginGate>
      </div>
    {:else if view === 'skill' && activeProject}
      <PluginGate pluginId="plugin.skills" title="Skills are disabled" description="Enable plugin.skills in Plugins to view skills.">
        <SkillDetail name={decodeURIComponent(page.params.name ?? '')} bind:path={skillPathText}
          onback={() => openView('skills')} />
      </PluginGate>
    {:else if view === 'usage'}
      <SettingsShell scope="global" tab="usage" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}>
        <PluginGate pluginId="plugin.usage" title="Usage is disabled" description="Enable plugin.usage in Plugins to view usage.">
          <Usage />
        </PluginGate>
      </SettingsContent>
    {:else if view === 'status'}
      <SettingsShell scope="global" tab="status" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}>
        <PluginGate pluginId="plugin.status" title="Status is disabled" description="Enable plugin.status in Plugins to view status.">
          <Status />
        </PluginGate>
      </SettingsContent>
    {:else if view === 'plugins'}
      <SettingsShell scope="global" tab="plugins" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}><Plugins /></SettingsContent>
    {:else if view === 'prompts'}
      <SettingsShell scope="global" tab="prompts" project={activeProject} />
      <SettingsContent animate={false} direction={viewDirection}><Prompts standalone /></SettingsContent>
    {:else if view === 'plugin'}
      {@render pluginView()}
    {:else if view === 'design' && activeProject}
      <FigcraftView
        project={activeProject}
        sessions={sessionRuntime.sessions}
        currentSessionId={designSession}
        onbacktofeed={(sid) => window.location.assign(sessionPath(activeProject.id, sid))}
      />
    {:else if view === 'project' && activeProject}
      <ProjectPage
        project={activeProject}
        tab={projectTab}
        sessionCount={sessionRuntime.projectSessionCount}
        onupdate={(project) => {
          sessionRuntime.projects = sessionRuntime.projects.map((existing) => (existing.id === project.id ? project : existing));
        }}
        ondelete={deleteProject}
        onskillopen={(name) => void goto(skillPath(activeProject.id, name))}
        onopendesign={() => {
          // The design canvas owns its own window: the installed app has no URL bar to come back with.
          window.open(designPath(activeProject.id, selected ?? designSession), '_blank', 'noopener');
        }}
      >
        <SessionList
          projects={sessionRuntime.projects}
          projectId={activeProject.id}
          sessions={sessionRuntime.sessions}
          models={sessionRuntime.models}
          statuses={sessionRuntime.statuses}
          builds={sessionRuntime.builds}
          hasMore={sessionRuntime.sessionsHasMore}
          loadingMore={sessionRuntime.sessionsLoadingMore}
          loading={sessionRuntime.loading}
          totalCount={sessionRuntime.sessionsTotal}
          onloadmore={sessionRuntime.loadMoreSessions}
          onfilterchange={sessionRuntime.handleSessionFilterChange}
          onselect={select}
          onrename={(session, title) => void renameSession(session, title)}
          ondelete={(session) => void deleteSession(session)}
          onnew={startSession}
        />
      </ProjectPage>
    {:else if view === 'cache' && current}
      <PluginGate pluginId="plugin.cache" title="Prompt cache is disabled" description="Enable plugin.cache in Plugins to view prompt cache.">
        <CacheView sessionId={current.id} status={sessionRuntime.feed.status} />
      </PluginGate>
    {:else if view === 'spec' && current}
      <PluginGate pluginId="plugin.spec" title="Spec is disabled" description="Enable plugin.spec in Plugins to view spec progress.">
        <SpecView sessionId={current.id} />
      </PluginGate>

    {:else if view === 'new'}
      {#key scope}
        <DraftSession sessionId={`draft:${scope ?? ''}`} models={sessionRuntime.models} project={scopeProject}
          bind:model={draftModel} onsubmit={submitDraft} />
      {/key}
    {:else if sessionCurrent}
      {@render sessionPane()}
    {:else}
      <div class="grid flex-1 place-items-center">
        <EmptyState icon={MessageSquare} title="No Session selected." description="Create one to start." actionLabel="New session" onaction={() => startSession()} />
      </div>
    {/if}
        </div>
      {/key}
      {/if}
    </div>
  </main>
</div>
{/if}

{#if view === 'session' && current && findOpen}
  <SessionFind items={sessionRuntime.feed.items} onselect={jumpTo} onclose={() => (findOpen = false)} triggerEl={findToggleEl} />
{/if}
{#if (view === 'session' || view === 'appSession') && sessionCurrent}
  {#key selected}
    <SessionDialog bind:open={detailsOpen} bind:tab={detailsTab} models={sessionRuntime.models}
      model={sessionCurrent?.model ?? ''} thoughtLevel={sessionCurrent?.thoughtLevel ?? ''}
      used={sessionRuntime.feed.usage?.used ?? null} size={contextSize} breakdown={sessionRuntime.feed.usage?.breakdown ?? null}
      disabled={working} onapply={applyModel} oncache={openCache} sessionId={selected ?? ''} />
  {/key}
{/if}

{@render children()}

<NewSessionDialog
  bind:open={newOpen}
  projects={listed}
  newProject={newProject}
  models={sessionRuntime.models}
  defaultModel={sessionRuntime.settings.default_model}
  oncreate={createSession}
  onclone={cloneProject}
/>

<CommandPalette
  open={paletteOpen}
  sessions={paletteSessions}
  onclose={() => (paletteOpen = false)}
  onsession={(session) => select(session.id)}
/>

<Toast />

