<script lang="ts">
  import '../app.css';
  import { beforeNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import type {
    Project,
    Session,
    Settings as SettingsDto
  } from '$lib/api/types';
  import { slideDown } from '$lib/motion';
  import Tooltip from '$lib/components/ui/tooltip.svelte';
  import Toast from '$lib/components/ui/toast.svelte';
  import { registerWorker, reportVisible, unlockSound } from '$lib/notify';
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
  import { sessionRuntime } from '$lib/sessionRuntime.svelte';
  import { chosenWindow, contextPct } from '$lib/contextMeter';
  import { splitAttachments, toPromptFile, toPromptImage } from '$lib/images';
  import { modelIconId } from '$lib/brands';
  import { afterProjectDelete, afterSessionDeletePath, cachePath, chosenDraftModel, designPath, newPath, newSessionProjects, projectPath, projectSwitchPath, projectTabOf, projectTabRedirect, sessionPath, skillPath, specPath, viewOf, viewPath, type Page, type View } from '$lib/route';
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
  let findJump = $state<{ id: string; n: number } | null>(null);
  let jumpSeq = 0;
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
  let sendChain: Promise<void> = Promise.resolve();
  let inFlightSends = 0;
  let optSeq = 0;
  const view = $derived<View>(viewOf(page.route.id));
  const selected = $derived(page.params.session ?? null);
  const designSession = $derived(view === 'design' ? page.url.searchParams.get('session') : null);
  const current = $derived(sessionRuntime.sessions.find((session) => session.id === selected) ?? (sessionRuntime.selectedSession?.id === selected ? sessionRuntime.selectedSession : null));
  const scope = $derived(page.params.project ?? null);
  const listed = $derived(newSessionProjects(scope, sessionRuntime.projects));
  const projectTab = $derived(projectTabOf(page.params.tab));
  const navKey = $derived(view === 'project' ? 'project' : view);
  const designAvailable = $derived(sessionRuntime.pluginsReady && resolveSlot('sidebar.nav').some((item) => item.id === 'core.sidebar.design'));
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
  const issuesPanelId = $derived(rightPanels.find((panel) => panel.id === 'issues')?.id ?? null);
  const editorDisabledReason = $derived(!settingsSession ? 'No session yet' : !editorPanelId ? 'Editor is unavailable' : '');
  const issuesDisabledReason = $derived(!settingsSession ? 'No session yet' : !issuesPanelId ? 'Issues is unavailable' : '');
  const draftOf = $derived(sessionRuntime.models.find((model) => model.id === draftModel) ?? null);
  const working = $derived(sessionRuntime.feed.status === 'working');
  const currentModel = $derived(sessionRuntime.models.find((model) => model.id === current?.model) ?? null);
  const liveThinking = $derived(currentModel?.source !== 'agy' && currentModel?.source !== 'claude');
  const contextSize = $derived(chosenWindow(currentModel?.context_window, sessionRuntime.feed.usage?.window));
  const contextPctValue = $derived(contextPct({ used: sessionRuntime.feed.usage?.used ?? 0, size: contextSize }));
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
    findOpen = false;
    findJump = null;
    return sessionRuntime.syncSelectedStream(id);
  });
  $effect(() => {
    sessionRuntime.ensureSelectedSession(selected);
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
    if (view !== 'new' || !sessionRuntime.models.length || draftProject === scope) return;
    draftProject = scope;
    draftModel = chosenDraftModel(sessionRuntime.models, sessionRuntime.settings.default_model);
  });

  async function sendDraft(text: string, files: File[], thoughtLevel: string) {
    const projectId = activeProject?.id;
    if (!projectId) throw new Error('Choose a Project first.');
    if (!draftModel) throw new Error('Choose a model first.');
    const split = splitAttachments(files);
    const images = await Promise.all(split.images.map(toPromptImage));
    const documents = await Promise.all(split.files.map(toPromptFile));
    const created = await api.createSession(projectId, undefined, draftModel, thoughtLevel || undefined);
    sessionRuntime.sessions = [created, ...sessionRuntime.sessions];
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

  async function sendPrompt(text: string, files: File[]) {
    const targetSession = selected;
    if (!targetSession) throw new Error('Select a Session first.');
    const isSteer = working || inFlightSends > 0;
    const optId = `opt-${++optSeq}`;
    const split = splitAttachments(files);
    const imagesCount = split.images.length || undefined;
    sessionRuntime.feed = {
      ...sessionRuntime.feed,
      status: isSteer ? sessionRuntime.feed.status : 'working',
      items: [
        ...sessionRuntime.feed.items,
        isSteer
          ? { id: optId, kind: 'steer', text, imagesCount, route: 'pending', optimistic: true }
          : { id: optId, kind: 'user', text, imagesCount, optimistic: true }
      ]
    };
    if (!isSteer) sessionRuntime.statuses = { ...sessionRuntime.statuses, [targetSession]: 'working' };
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
        sessionRuntime.feed = {
          ...sessionRuntime.feed,
          items: sessionRuntime.feed.items.filter((item) => item.id !== optId),
          status: !isSteer && !hadOtherWork ? 'idle' : sessionRuntime.feed.status
        };
        if (!isSteer && !hadOtherWork) sessionRuntime.statuses = { ...sessionRuntime.statuses, [targetSession]: 'idle' };
      }
      throw cause;
    } finally {
      inFlightSends = Math.max(0, inFlightSends - 1);
    }
  }

  async function applyModel(input: { model: string; thoughtLevel: string }) {
    if (!selected) throw new Error('Select a Session first.');
    const updated = await api.updateSession(selected, input);
    sessionRuntime.sessions = sessionRuntime.sessions.map((item) => item.id === updated.id ? updated : item);
  }

  async function cancel() {
    if (!selected) return;
    try {
      await api.cancel(selected);
      sessionRuntime.feed = { ...sessionRuntime.feed, status: 'idle' };
      sessionRuntime.statuses = { ...sessionRuntime.statuses, [selected]: 'idle' };
    } catch (cause) {
      sessionRuntime.fail(cause);
    }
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
    sessionRuntime.sessions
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
  const commandEnabled = (id: string) => !commandPlugin[id] || (sessionRuntime.pluginsReady && pluginStore.isEnabled(commandPlugin[id]));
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
    ...sessionRuntime.projects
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
      ready={sessionRuntime.pluginsReady}
      projects={sessionRuntime.projects}
      projectId={activeProject?.id ?? null}
      selectedId={selected}
      models={sessionRuntime.models}
      sessions={sessionRuntime.sessions}
      statuses={sessionRuntime.statuses}
      builds={sessionRuntime.builds}
      hasMore={sessionRuntime.sessionsHasMore}
      loadingMore={sessionRuntime.sessionsLoadingMore}
      totalCount={sessionRuntime.sessionsTotal}
      onloadmore={sessionRuntime.loadMoreSessions}
      onfilterchange={sessionRuntime.handleSessionFilterChange}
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
                class="inline-flex min-w-0 items-center gap-1.5 font-mono text-[10px] font-medium tracking-[0.02em] text-[#EEA78C] sm:hidden"
                aria-label="Open context details"
                title="Context usage"
                onpointerdown={(event) => event.stopPropagation()}
                onclick={(event) => { event.stopPropagation(); detailsTab = 'context'; detailsOpen = true; }}
              >
                <span class="size-1.5 shrink-0 rounded-full bg-[#EB5324] shadow-[0_0_8px_rgba(235,83,36,0.8)]" aria-hidden="true"></span>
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
              ? 'border-[#EB5324]/35 bg-[#1E2334] text-[#EEA78C]'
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
                  ? 'bg-[#1E2334] text-[#EEA78C]'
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
                  ? 'bg-[#1E2334] text-[#EEA78C]'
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
                ? 'bg-[#1E2334] text-[#EEA78C]'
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
        <SessionFind items={sessionRuntime.feed.items} onselect={jumpTo} onclose={() => (findOpen = false)} />
      {/if}
    {/if}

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

    {#if view === 'settings'}
      <SettingsShell scope="global" tab="settings" project={activeProject} />
      <SettingsContent>
        <Settings
          settings={sessionRuntime.settings}
          models={sessionRuntime.models}
          saving={settingsSaving}
          onsave={(next) => void saveSettings(next)}
        />
      </SettingsContent>
    {:else if view === 'providers'}
      <SettingsShell scope="global" tab="providers" project={activeProject} />
      <SettingsContent><Providers onmodels={(list) => (sessionRuntime.models = list)} /></SettingsContent>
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
          totalCount={sessionRuntime.sessionsTotal}
          onloadmore={sessionRuntime.loadMoreSessions}
          onfilterchange={sessionRuntime.handleSessionFilterChange}
          onselect={select}
          onrename={(session, title) => void renameSession(session, title)}
          ondelete={(session) => void deleteSession(session)}
        />
      </ProjectPage>
    {:else if sessionRuntime.loading}
      <div class="grid flex-1 place-items-center text-[13px] text-fg-3">Loading…</div>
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
        status={sessionRuntime.statuses[current.id] ?? 'idle'}
        {working}
        used={sessionRuntime.feed.usage?.used ?? null}
        {contextSize}
        breakdown={sessionRuntime.feed.usage?.breakdown ?? null}
        oncache={openCache}
        onreload={(id) => { void reloadPlugin(id).catch((cause) => sessionRuntime.fail(cause)); }}
        onaddcontext={addComposerContext}
        onremovecontext={removeComposerContext}
        onnavigate={(next) => { void goto(viewPath(current.projectId, next)); }}
        onproject={() => { void goto(projectPath(current.projectId, 'general')); }}
        onnew={() => { void goto(newPath(current.projectId)); }}
        onpalette={() => { paletteOpen = true; }}
        registerback={setRightPanelBack}
      >
        <Feed feed={sessionRuntime.feed} projectId={current.projectId} sessionId={current.id} {liveThinking} hasMore={sessionRuntime.hasMore} loadingMore={sessionRuntime.loadingMore} {findJump} onloadmore={sessionRuntime.loadEarlier} />
        {#key selected}
          {#if isOneShot(current.reviewerRole)}
            <p class="px-4 pb-3 text-center text-[12px] text-fg-3">One-shot Goldfish: ask the main Session for follow-up.</p>
          {:else}
          <Composer
            sessionId={selected ?? ''}
            working={working}
            contextUsed={sessionRuntime.feed.usage?.used ?? null}
            contextSize={contextSize}
            model={currentModel?.label ?? current.model}
            modelId={current.model}
            models={sessionRuntime.models}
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
          <SessionDialog bind:open={detailsOpen} bind:tab={detailsTab} models={sessionRuntime.models}
            model={current.model} thoughtLevel={current.thoughtLevel ?? ''}
            used={sessionRuntime.feed.usage?.used ?? null} size={contextSize} breakdown={sessionRuntime.feed.usage?.breakdown ?? null}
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
  models={sessionRuntime.models}
  defaultModel={sessionRuntime.settings.default_model}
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

