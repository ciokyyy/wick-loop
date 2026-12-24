import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { toast } from '$lib/toast';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pollBuilds } from '$lib/buildPoll';
import { pluginStore } from '$lib/plugins/store.svelte';
import { appsStore } from '$lib/apps/store.svelte';
import { sessionRuntime } from '$lib/sessionRuntime.svelte';
import Layout from './+layout.svelte';
import { finishHeld, holdAnimations } from '../test-motion';
import { afterNavigate, beforeNavigate, goto } from '$app/navigation';

const pageState = vi.hoisted(() => ({
  set: (_id: string, _url: string, _params: Record<string, string | undefined> = {}) => {}
}));

vi.mock('$app/state', async () => {
  const { SvelteMap } = await import('svelte/reactivity');
  const store = new SvelteMap<string, unknown>([
    ['route', { id: '/usage' }],
    ['params', {}],
    ['url', new URL('http://localhost/usage')]
  ]);
  pageState.set = (id, url, params = {}) => {
    store.set('route', { id });
    store.set('params', params);
    store.set('url', new URL(`http://localhost${url}`));
  };
  return {
    page: {
      get route() { return store.get('route'); },
      get params() { return store.get('params'); },
      get url() { return store.get('url'); }
    }
  };
});
vi.mock('$app/navigation', () => ({
  goto: vi.fn(async () => {}),
  beforeNavigate: vi.fn(),
  afterNavigate: vi.fn()
}));
vi.mock('$lib/notify', () => ({
  playAlert: vi.fn(),
  registerWorker: vi.fn(async () => {}),
  reportVisible: vi.fn(),
  unlockSound: vi.fn()
}));
vi.mock('$lib/buildPoll', () => ({ pollBuilds: vi.fn(() => vi.fn()), pollVisible: vi.fn(() => () => {}) }));

const child = createRawSnippet(() => ({ render: () => '<p>route child</p>' }));

const entry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

const session = {
  id: 's1',
  projectId: 'p1',
  title: 'Session one',
  model: 'gemini-3.8-flash',
  thoughtLevel: '',
  createdAt: 1,
  updatedAt: 1
};

const project = {
  id: 'p1',
  name: 'Project one',
  root: '/tmp/p1',
  createdAt: 1,
  updatedAt: 1
};

const project2 = {
  id: 'p2',
  name: 'Project two',
  root: '/tmp/p2',
  createdAt: 1,
  updatedAt: 1
};

const settings = {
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

const appSession = { ...session, id: 'as1', projectId: 'ap1', title: 'App session one' };

function appPluginFor(id = 'smoke-app-default', layout: 'default' | 'custom' = 'default'): PluginStatusDto {
  const title = layout === 'custom' ? 'Smoke App Custom' : 'Smoke App Default';
  return {
    ...entry(id, true),
    kind: 'external',
    appProjectId: 'ap1',
    state: 'running',
    manifest: {
      title, version: '1.0.0', capabilities: [], hasDevUrl: false, hasMcp: false, hasServer: true,
      ui: { entry: 'ui/app.mjs' },
      app: { title, icon: layout === 'custom' ? 'layout-grid' : 'sparkles', entry: 'ui/app.mjs', layout }
    }
  } as never;
}

function appProjectFor(id = 'smoke-app-default', title = 'Smoke App Default') {
  return { id: 'ap1', name: title, root: '/tmp/ap1', kind: 'app', appPluginId: id, tools: [], createdAt: 1, updatedAt: 1 };
}

class FakeEventSource {
  static instances: FakeEventSource[] = [];
  url: string;
  onmessage: ((message: MessageEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  listeners = new Map<string, Array<(message: MessageEvent) => void>>();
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
  close() {}
}

function setPage(id: string, url: string, params: Record<string, string | undefined> = {}) {
  pageState.set(id, url, params);
}

function stubBoot(plugins: PluginStatusDto[] | Promise<PluginStatusDto[]>, sessions: unknown[] = [], projects = sessions.length ? [project] : [], models: unknown[] = [], apps: unknown[] = []) {
  const listPlugins = vi.spyOn(api, 'listPlugins').mockReturnValue(
    (Array.isArray(plugins) ? Promise.resolve(plugins) : plugins) as never
  );
  vi.spyOn(api, 'listProjects').mockResolvedValue(projects as never);
  vi.spyOn(api, 'listSessionsPage').mockResolvedValue({
    sessions,
    total: sessions.length,
    hasMore: false
  } as never);
  vi.spyOn(api, 'listModels').mockResolvedValue(models as never);
  vi.spyOn(api, 'getSettings').mockResolvedValue(settings as never);
  vi.spyOn(api, 'listApps').mockResolvedValue(apps as never);
  return listPlugins;
}

const emptyState = (view: { container: HTMLElement }) =>
  view.container.querySelector('wick-empty-state');

function resetAppsStore() {
  appsStore.apps = [];
  appsStore.statuses = {};
  appsStore.sessions = {};
  appsStore.loading = false;
  appsStore.loaded = false;
  appsStore.error = null;
}

beforeEach(() => {
  vi.stubGlobal('EventSource', FakeEventSource);
  FakeEventSource.instances = [];
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    addEventListener() {},
    removeEventListener() {}
  }));
  localStorage.setItem('wick.sidebar', 'closed');
  vi.mocked(goto).mockReset();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  resetAppsStore();
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.clearAllMocks();
  localStorage.clear();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  resetAppsStore();
});

it('waits for plugins before mounting Usage when usage is disabled', async () => {
  setPage('/usage', '/usage');
  let resolvePlugins!: (plugins: PluginStatusDto[]) => void;
  const pending = new Promise<PluginStatusDto[]>((resolve) => {
    resolvePlugins = resolve;
  });
  stubBoot(pending);
  const providers = vi.spyOn(api, 'listProviders').mockResolvedValue([] as never);
  const usage = vi.spyOn(api, 'providerUsage').mockResolvedValue({ windows: [], balance: null } as never);

  const view = render(Layout, { children: child });
  expect(screen.getAllByRole('status').some((node) => node.textContent?.includes('Loading'))).toBe(true);
  expect(providers).not.toHaveBeenCalled();
  expect(usage).not.toHaveBeenCalled();

  resolvePlugins([entry('plugin.usage', false)]);
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Usage is disabled'));
  expect(providers).not.toHaveBeenCalled();
  expect(usage).not.toHaveBeenCalled();
});

it('does not mount Status when status is disabled', async () => {
  setPage('/status', '/status');
  stubBoot([entry('plugin.status', false)]);
  const system = vi.spyOn(api, 'systemStatus').mockResolvedValue({} as never);
  const binaries = vi.spyOn(api, 'binariesStatus').mockResolvedValue({} as never);
  const tokens = vi.spyOn(api, 'tokenStatus').mockResolvedValue({} as never);

  const view = render(Layout, { children: child });
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Status is disabled'));
  expect(system).not.toHaveBeenCalled();
  expect(binaries).not.toHaveBeenCalled();
  expect(tokens).not.toHaveBeenCalled();
});

it('does not load cache or poll builds when cache and spec are disabled', async () => {
  setPage('/p/[project]/s/[session]/cache', '/p/p1/s/s1/cache', { project: 'p1', session: 's1' });
  stubBoot([entry('plugin.cache', false), entry('plugin.spec', false)], [session]);
  const sessionUsage = vi.spyOn(api, 'sessionUsage').mockResolvedValue([] as never);
  vi.mocked(pollBuilds).mockReturnValue(vi.fn());

  const view = render(Layout, { children: child });
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Prompt cache is disabled'));
  expect(sessionUsage).not.toHaveBeenCalled();
  expect(pollBuilds).not.toHaveBeenCalled();
});

it('gates SpecView and starts and stops build polling reactively', async () => {
  setPage('/p/[project]/s/[session]/spec', '/p/p1/s/s1/spec', { project: 'p1', session: 's1' });
  let resolvePlugins!: (plugins: PluginStatusDto[]) => void;
  const pending = new Promise<PluginStatusDto[]>((resolve) => {
    resolvePlugins = resolve;
  });
  stubBoot(pending, [session]);
  const sessionBuild = vi.spyOn(api, 'sessionBuild').mockReturnValue(new Promise(() => {}) as never);
  const stop = vi.fn();
  vi.mocked(pollBuilds).mockReturnValue(stop);

  const view = render(Layout, { children: child });
  expect(pollBuilds).not.toHaveBeenCalled();

  resolvePlugins([entry('plugin.spec', false)]);
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Spec is disabled'));
  expect(pollBuilds).not.toHaveBeenCalled();
  expect(sessionBuild).not.toHaveBeenCalled();

  pluginStore.plugins = [entry('plugin.spec', true)];
  await waitFor(() => expect(pollBuilds).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(sessionBuild).toHaveBeenCalledWith('s1'));

  pluginStore.plugins = [entry('plugin.spec', false)];
  await waitFor(() => expect(stop).toHaveBeenCalledTimes(1));
  expect(sessionBuild).toHaveBeenCalledTimes(1);
});

it('does not mount Skills when plugin.skills is disabled', async () => {
  setPage('/skills', '/skills');
  stubBoot([entry('plugin.skills', false)]);
  const skills = vi.spyOn(api, 'listSkills').mockResolvedValue([] as never);

  const view = render(Layout, { children: child });
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Skills are disabled'));
  expect(skills).not.toHaveBeenCalled();
});

it('does not mount SkillDetail when plugin.skills is disabled', async () => {
  setPage('/skills/[name]', '/p/p1/skills/web-ui', { project: 'p1', name: 'web-ui' });
  stubBoot([entry('plugin.skills', false)], [session]);
  const detail = vi.spyOn(api, 'skillDetail').mockResolvedValue({} as never);


  const history = vi.spyOn(api, 'skillHistory').mockResolvedValue([] as never);

  const view = render(Layout, { children: child });
  await waitFor(() => expect(emptyState(view)?.getAttribute('title')).toBe('Skills are disabled'));
  expect(detail).not.toHaveBeenCalled();
  expect(history).not.toHaveBeenCalled();
});

it('boots with only the first 10 sessions page', async () => {
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false)], [session]);
  const legacy = vi.spyOn(api, 'listSessions');

  render(Layout, { children: child });
  await waitFor(() => expect(api.listSessionsPage).toHaveBeenCalledWith({ projectId: 'p1', limit: 10, offset: 0 }));
  expect(legacy).not.toHaveBeenCalled();
});

it('parses x-total-count and x-has-more from listSessionsPage', async () => {
  vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify([session]), {
    status: 200,
    headers: {
      'content-type': 'application/json',
      'x-total-count': '42',
      'x-has-more': 'true'
    }
  }));
  await expect(api.listSessionsPage({ limit: 10, offset: 0 })).resolves.toEqual({
    sessions: [session],
    total: 42,
    hasMore: true
  });
});

it('listSessionsPage falls back to root count when pagination headers are absent', async () => {
  vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify([
    session,
    { ...session, id: 's2', parentId: 's1', title: 'Child' }
  ]), {
    status: 200,
    headers: { 'content-type': 'application/json' }
  }));
  await expect(api.listSessionsPage({ limit: 10, offset: 0 })).resolves.toEqual({
    sessions: [session, expect.objectContaining({ id: 's2', parentId: 's1' })],
    total: 1,
    hasMore: false
  });
});

it('loads the next 10 sessions at offset 10 when the sidebar scrolls near the bottom', async () => {
  const now = Date.now();
  const page0 = Array.from({ length: 10 }, (_, index) => ({
    ...session,
    id: `a${index}`,
    title: `Page A ${index}`,
    updatedAt: now - index * 1000
  }));
  const page1 = Array.from({ length: 10 }, (_, index) => ({
    ...session,
    id: `b${index}`,
    title: `Page B ${index}`,
    updatedAt: now - (index + 10) * 1000
  }));
  setPage('/p/[project]/project/[tab]', '/p/p1/project/sessions', { project: 'p1', tab: 'sessions' });
  stubBoot([entry('plugin.usage', false)], [...page0, ...page1]);
  vi.mocked(api.listSessionsPage).mockImplementation((query) =>
    Promise.resolve(query?.offset === 10
      ? { sessions: page1, total: 20, hasMore: false }
      : { sessions: page0, total: 20, hasMore: true }) as never
  );
  localStorage.setItem('wick.sidebar', 'open');

  const view = render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByText('Page A 0').length).toBeGreaterThan(0));
  expect(api.listSessionsPage).toHaveBeenCalledWith({ projectId: 'p1', limit: 10, offset: 0 });
  const viewport = view.container.querySelector<HTMLElement>('aside [data-slot="scroll-area-viewport"]')!;
  Object.defineProperty(viewport, 'scrollHeight', { configurable: true, value: 2400 });
  Object.defineProperty(viewport, 'clientHeight', { configurable: true, value: 640 });
  Object.defineProperty(viewport, 'scrollTop', { configurable: true, writable: true, value: 1700 });
  await fireEvent.scroll(viewport);
  await waitFor(() => expect(api.listSessionsPage).toHaveBeenCalledWith(expect.objectContaining({ projectId: 'p1', limit: 10, offset: 10 })));
  await waitFor(() => expect(screen.getAllByText('Page B 0').length).toBeGreaterThan(0));
});

it('resets pagination and loads the first page when switching Projects', async () => {
  const now = Date.now();
  const page0 = Array.from({ length: 10 }, (_, index) => ({
    ...session,
    id: `a${index}`,
    title: `Page A ${index}`,
    updatedAt: now - index * 1000
  }));
  const p2session = { ...session, id: 'p2s', projectId: 'p2', title: 'Project two session' };
  setPage('/p/[project]/project/[tab]', '/p/p1/project/sessions', { project: 'p1', tab: 'sessions' });
  stubBoot([entry('plugin.usage', false)], page0, [project, project2]);
  vi.mocked(api.listSessionsPage).mockImplementation((query) =>
    Promise.resolve(query?.projectId === 'p2'
      ? { sessions: [p2session], total: 1, hasMore: false }
      : query?.limit === 1
        ? { sessions: [], total: 20, hasMore: true }
        : { sessions: page0, total: 20, hasMore: true }) as never
  );
  localStorage.setItem('wick.sidebar', 'open');

  render(Layout, { children: child });
  await waitFor(() => expect(api.listSessionsPage).toHaveBeenCalledWith({ projectId: 'p1', limit: 10, offset: 0 }));
  await waitFor(() => expect(screen.getAllByText('Page A 0').length).toBeGreaterThan(0));
  setPage('/p/[project]/project/[tab]', '/p/p2/project/sessions', { project: 'p2', tab: 'sessions' });
  await waitFor(() => expect(api.listSessionsPage).toHaveBeenCalledWith({ projectId: 'p2', limit: 10, offset: 0 }));
  await waitFor(() => expect(screen.getAllByText('Project two session').length).toBeGreaterThan(0));
});

it('closes the right panel on browser back instead of navigating', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  const navigate = vi.mocked(beforeNavigate).mock.calls.at(-1)?.[0];
  expect(navigate).toBeTypeOf('function');
  const cancel = vi.fn();
  navigate?.({ type: 'popstate', to: { url: new URL('http://localhost/p/p1') }, willUnload: false, cancel } as never);
  expect(cancel).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
  const nextCancel = vi.fn();
  navigate?.({ type: 'popstate', to: { url: new URL('http://localhost/p/p1') }, willUnload: false, cancel: nextCancel } as never);
  expect(nextCancel).not.toHaveBeenCalled();
});

it('closes the right panel when navigating away', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  const navigate = vi.mocked(beforeNavigate).mock.calls.at(-1)?.[0];
  const cancel = vi.fn();
  navigate?.({ type: 'goto', to: { url: new URL('http://localhost/p/p1') }, willUnload: false, cancel } as never);
  expect(cancel).not.toHaveBeenCalled();
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('closes any open right panel from the mobile header button', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  const menu = await screen.findByRole('navigation', { name: 'Menu' });
  await fireEvent.click(within(menu).getByRole('button', { name: /Context/ }));
  expect(screen.getByTestId('right-panel').textContent).toContain('Context');
  const mobileToggle = screen.getByLabelText('Open session menu');
  expect(mobileToggle.getAttribute('aria-expanded')).toBe('true');
  await fireEvent.click(mobileToggle);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('closes the right panel instead of leaving the session from the header back button', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  const back = screen.getByLabelText('Back to Sessions');
  const event = new MouseEvent('click', { bubbles: true, cancelable: true });
  expect(back.dispatchEvent(event)).toBe(false);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('steps back from a right-panel tab to the hub before closing from the mobile header button', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  const menu = await screen.findByRole('navigation', { name: 'Menu' });
  await fireEvent.click(within(menu).getByRole('button', { name: /Context/ }));
  expect(screen.getByTestId('right-panel').textContent).toContain('Context');
  const back = screen.getByLabelText('Back to Sessions');
  let event = new MouseEvent('click', { bubbles: true, cancelable: true });
  expect(back.dispatchEvent(event)).toBe(false);
  await waitFor(() => expect(screen.getByRole('navigation', { name: 'Menu' })).toBeTruthy());
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  event = new MouseEvent('click', { bubbles: true, cancelable: true });
  expect(back.dispatchEvent(event)).toBe(false);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('expands the auto-collapsed sidebar from the Show sidebar button', async () => {
  setPage('/usage', '/usage');
  stubBoot([]);
  const view = render(Layout, { children: child });
  const aside = view.container.querySelector<HTMLElement>('aside[aria-label="Sessions sidebar"]')!;
  expect(aside.className).toContain('w-[62px]');
  await fireEvent.click(screen.getByLabelText('Show sidebar'));
  await waitFor(() => expect(aside.className).toContain('w-[276px]'));
  expect(screen.getByLabelText('Hide sidebar')).toBeTruthy();
  await fireEvent.click(screen.getByLabelText('Hide sidebar'));
  await waitFor(() => expect(aside.className).toContain('w-[62px]'));
  expect(localStorage.getItem('wick.sidebar')).toBe('closed');
});

async function openSettingsMenu() {
  let gear: HTMLElement | undefined;
  await waitFor(() => {
    gear = screen.getAllByLabelText('Settings').find((el) => el.classList.contains('sm:size-9'));
    expect(gear).toBeTruthy();
  });
  await fireEvent.click(gear!);
}
it('closes the settings sheet first from the header back button while a right panel stays open', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  await openSettingsMenu();
  expect(screen.getByLabelText('Settings menu')).toBeTruthy();
  const back = screen.getByLabelText('Back to Sessions');
  const event = new MouseEvent('click', { bubbles: true, cancelable: true });
  expect(back.dispatchEvent(event)).toBe(false);
  await waitFor(() => expect(screen.queryByLabelText('Settings menu')).toBeNull());
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  const next = new MouseEvent('click', { bubbles: true, cancelable: true });
  expect(back.dispatchEvent(next)).toBe(false);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('closes the settings sheet on browser back before the right panel', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await fireEvent.click(await screen.findByLabelText('Toggle session panel'));
  await openSettingsMenu();
  expect(screen.getByLabelText('Settings menu')).toBeTruthy();
  const navigate = vi.mocked(beforeNavigate).mock.calls.at(-1)?.[0];
  expect(navigate).toBeTypeOf('function');
  const cancel = vi.fn();
  navigate?.({ type: 'popstate', to: { url: new URL('http://localhost/p/p1') }, willUnload: false, cancel } as never);
  expect(cancel).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(screen.queryByLabelText('Settings menu')).toBeNull());
  expect(screen.getByTestId('right-panel')).toBeTruthy();
  const nextCancel = vi.fn();
  navigate?.({ type: 'popstate', to: { url: new URL('http://localhost/p/p1') }, willUnload: false, cancel: nextCancel } as never);
  expect(nextCancel).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
});

it('opens the latest project session on the Editor panel from a project route', async () => {
  const newer = { ...session, id: 's2', title: 'Session two', updatedAt: 2 };
  const wickslate: PluginStatusDto = {
    ...entry('wickslate', true),
    kind: 'external',
    manifest: {
      title: 'Wickslate',
      version: '1.0.0',
      capabilities: [],
      hasDevUrl: false,
      hasMcp: false,
      hasServer: false,
      ui: {
        entry: 'ui/entry.js',
        slots: [{ slot: 'session.rightPanel', id: 'wickslate', title: 'Editor', icon: 'layout', order: 15 }]
      }
    }
  };
  setPage('/p/[project]/project/[tab]', '/p/p1/project/sessions', { project: 'p1', tab: 'sessions' });
  stubBoot([wickslate], [session, newer]);
  render(Layout, { children: child });
  await openSettingsMenu();
  const nav = screen.getByLabelText('Settings menu');
  await waitFor(() => expect(within(nav).getByRole('button', { name: /^Editor/ }).hasAttribute('disabled')).toBe(false));
  vi.mocked(goto).mockClear();
  await fireEvent.click(within(nav).getByRole('button', { name: /^Editor/ }));
  await waitFor(() => expect(goto).toHaveBeenCalledWith('/p/p1/s/s2'));
});

it('opens the Docs panel for the current session and disables Editor when its plugin is absent', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  render(Layout, { children: child });
  await openSettingsMenu();
  const nav = screen.getByLabelText('Settings menu');
  await waitFor(() => expect(within(nav).getByText('Editor is unavailable')).toBeTruthy());
  expect(within(nav).getByRole('button', { name: /^Editor/ }).hasAttribute('disabled')).toBe(true);
  expect(within(nav).getByRole('button', { name: /^Docs/ }).hasAttribute('disabled')).toBe(false);
  await fireEvent.click(within(nav).getByRole('button', { name: /^Docs/ }));
  await waitFor(() => expect(screen.queryByLabelText('Settings menu')).toBeNull());
  await waitFor(() => expect(screen.getByTestId('right-panel').textContent).toContain('Docs'));
});

it('disables Editor and Docs with a reason when the project has no session', async () => {
  setPage('/p/[project]/project/[tab]', '/p/p1/project/sessions', { project: 'p1', tab: 'sessions' });
  stubBoot([], [], [project]);
  render(Layout, { children: child });
  await openSettingsMenu();
  const nav = screen.getByLabelText('Settings menu');
  await waitFor(() => expect(within(nav).getAllByText('No session yet')).toHaveLength(2));
  expect(within(nav).getByRole('button', { name: /^Editor/ }).hasAttribute('disabled')).toBe(true);
  expect(within(nav).getByRole('button', { name: /^Docs/ }).hasAttribute('disabled')).toBe(true);
});

it('shows the project sidebar gear on desktop for the new-session route and opens Docs', async () => {
  const newer = { ...session, id: 's2', title: 'Session two', updatedAt: 2 };
  setPage('/p/[project]/new', '/p/p1/new', { project: 'p1' });
  stubBoot([], [session, newer]);
  render(Layout, { children: child });
  let gear: HTMLElement | undefined;
  await waitFor(() => {
    gear = screen.getAllByLabelText('Settings').find((el) => el.classList.contains('sm:size-9'));
    expect(gear).toBeTruthy();
  });
  expect(gear!.closest('.lg\\:hidden')).toBeNull();
  await fireEvent.click(gear!);
  const nav = await screen.findByLabelText('Settings menu');
  vi.mocked(goto).mockClear();
  await fireEvent.click(within(nav).getByRole('button', { name: /^Docs/ }));
  await waitFor(() => expect(goto).toHaveBeenCalledWith('/p/p1/s/s2'));
});
it('flushes buffered SSE events when the tab becomes visible or focused', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  localStorage.setItem('wick.sidebar', 'open');
  vi.spyOn(globalThis, 'requestAnimationFrame').mockImplementation(() => 1);
  vi.spyOn(globalThis, 'cancelAnimationFrame').mockImplementation(() => {});
  const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
  render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByText('Session one').length).toBeGreaterThan(0));
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
    expect(stream).toBeTruthy();
  });
  stream!.emit('snapshot', { status: { state: 'idle' } });
  const sendTitle = (seq: number, title: string) => {
    stream!.onmessage?.(new MessageEvent('message', {
      data: JSON.stringify({ sessionId: 's1', seq, kind: 'session_title', data: { title } })
    }));
  };

  sendTitle(1, 'Visible title');
  expect(screen.queryByText('Visible title')).toBeNull();
  visibility.mockReturnValue('visible');
  document.dispatchEvent(new Event('visibilitychange'));
  await waitFor(() => expect(screen.getAllByText('Visible title').length).toBeGreaterThan(0));

  visibility.mockReturnValue('hidden');
  sendTitle(2, 'Focused title');
  expect(screen.queryByText('Focused title')).toBeNull();
  visibility.mockReturnValue('visible');
  window.dispatchEvent(new Event('focus'));
  await waitFor(() => expect(screen.getAllByText('Focused title').length).toBeGreaterThan(0));
});

it('buffers initial replay events until the snapshot and flushes them as one silent batch', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  localStorage.setItem('wick.sidebar', 'closed');
  const frames: FrameRequestCallback[] = [];
  vi.spyOn(globalThis, 'requestAnimationFrame').mockImplementation((callback) => {
    frames.push(callback);
    return frames.length;
  });
  vi.spyOn(globalThis, 'cancelAnimationFrame').mockImplementation(() => {});
  const animate = vi.spyOn(Element.prototype, 'animate');
  render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByText('Session one').length).toBeGreaterThan(0));
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
    expect(stream).toBeTruthy();
  });
  await waitFor(() => expect(sessionRuntime.hydrating).toBe(true));
  const framesBefore = frames.length;
  const animateBefore = animate.mock.calls.length;
  const now = Date.now();
  stream!.emit('message', { sessionId: 's1', seq: 1, kind: 'prompt', data: { text: 'Replay prompt' }, at: now - 100 });
  stream!.emit('message', { sessionId: 's1', seq: 2, kind: 'assistant_chunk', data: { text: 'Replay ' }, at: now - 90 });
  stream!.emit('message', { sessionId: 's1', seq: 3, kind: 'assistant_chunk', data: { text: 'answer' }, at: now - 80 });
  expect(frames.length).toBe(framesBefore);
  expect(sessionRuntime.feed.items).toEqual([]);
  expect(screen.queryByText('Replay prompt')).toBeNull();

  stream!.emit('snapshot', { status: { state: 'idle' }, usage: { inputTokens: 12, contextWindow: 100 } });
  await waitFor(() => expect(screen.getByText('Replay prompt')).toBeTruthy());
  expect(sessionRuntime.feed.items.map((item) => item.kind)).toEqual(['user', 'assistant']);
  expect(sessionRuntime.feed.items[1].text).toBe('Replay answer');
  expect(sessionRuntime.feed.status).toBe('idle');
  await waitFor(() => expect(sessionRuntime.hydrating).toBe(false));
  expect(animate.mock.calls.length).toBe(animateBefore);
  expect(document.querySelector('.stream-beam')).toBeNull();

  stream!.emit('message', { sessionId: 's1', seq: 4, kind: 'assistant_chunk', data: { text: ' live' }, at: now + 10 });
  await waitFor(() => expect(frames.length).toBeGreaterThan(framesBefore));
  frames[frames.length - 1](0);
  await waitFor(() => expect(sessionRuntime.feed.items.at(-1)?.text).toContain('live'));
  expect(animate.mock.calls.length).toBeGreaterThan(animateBefore);
});

it('flushes buffered replay events after the 1.5 s fallback when snapshot is missing', async () => {
  vi.useFakeTimers();
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  localStorage.setItem('wick.sidebar', 'closed');
  vi.spyOn(globalThis, 'requestAnimationFrame').mockImplementation(() => 1);
  vi.spyOn(globalThis, 'cancelAnimationFrame').mockImplementation(() => {});
  const animate = vi.spyOn(Element.prototype, 'animate');
  render(Layout, { children: child });
  let stream: FakeEventSource | undefined;
  for (let i = 0; i < 20 && !stream; i++) {
    await vi.advanceTimersByTimeAsync(1);
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
  }
  expect(stream).toBeTruthy();
  const animateBefore = animate.mock.calls.length;
  stream!.emit('message', { sessionId: 's1', seq: 1, kind: 'prompt', data: { text: 'Fallback prompt' }, at: Date.now() });
  expect(sessionRuntime.feed.items).toEqual([]);
  await vi.advanceTimersByTimeAsync(1400);
  expect(sessionRuntime.feed.items).toEqual([]);
  expect(screen.queryByText('Fallback prompt')).toBeNull();
  await vi.advanceTimersByTimeAsync(100);
  expect(sessionRuntime.feed.items.map((item) => item.kind)).toEqual(['user']);
  expect(screen.getByText('Fallback prompt')).toBeTruthy();
  expect(sessionRuntime.hydrating).toBe(false);
  expect(animate.mock.calls.length).toBe(animateBefore);
});

it('keeps the header quota pill visible during a working turn', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([entry('plugin.usage', true)], [session]);
  vi.mocked(api.listModels).mockResolvedValue([{
    id: 'gemini-3.8-flash', provider: 'anthropic', label: 'Claude', kind: 'chat',
    efforts: [], image_input: true, context_window: 200000,
    source: 'claude', stale: false, updated_at: 0
  }] as never);
  const usage = vi.spyOn(api, 'providerUsage').mockResolvedValue({
    windows: [{ label: '5-hour', usedPercent: 42, resetsAt: null }]
  } as never);
  render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByText('Session one').length).toBeGreaterThan(0));
  const quota = await screen.findByRole('button', { name: 'Quota windows' });
  expect(quota.textContent).toContain('42%');
  expect(usage).toHaveBeenCalledWith('claude');
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
    expect(stream).toBeTruthy();
  });
  stream!.emit('snapshot', { status: { state: 'working' } });
  await waitFor(() => expect(sessionRuntime.feed.status).toBe('working'));
  expect(screen.getByRole('button', { name: 'Quota windows' }).textContent).toContain('42%');
});
it('navigates a new session before prompting and restores the draft on a pre-202 failure', async () => {
  setPage('/p/[project]/new', '/p/p1/new', { project: 'p1' });
  const model = {
    id: 'gemini-3.8-flash', provider: 'agy', label: 'Gemini', kind: 'chat',
    efforts: [], image_input: true, context_window: 200000,
    source: 'agy', stale: false, updated_at: 0
  };
  stubBoot([], [], [project], [model]);
  const created = { ...session, id: 's-new', title: '' };
  vi.spyOn(api, 'createSession').mockResolvedValue(created as never);
  const calls: string[] = [];
  vi.mocked(goto).mockImplementation(async (path) => {
    calls.push(`goto:${String(path)}`);
    setPage('/p/[project]/s/[session]', String(path), { project: 'p1', session: 's-new' });
  });
  let rejectPrompt!: (cause: Error) => void;
  const prompt = vi.spyOn(api, 'prompt').mockImplementation((...args) => {
    calls.push('prompt');
    void args;
    return new Promise<undefined>((_, reject) => { rejectPrompt = reject; });
  });
  localStorage.setItem('wick-loop:draft-voice:s-new', '1');
  const toastError = vi.spyOn(toast, 'error').mockImplementation(() => '' as never);
  render(Layout, { children: child });
  const box = await screen.findByLabelText('Message');
  await fireEvent.input(box, { target: { value: 'hello from new' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(prompt).toHaveBeenCalled());
  expect(calls).toEqual(['goto:/p/p1/s/s-new', 'prompt']);
  expect(prompt).toHaveBeenCalledWith('s-new', 'hello from new', [], [], { async: true });

  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.find((source) => source.url.includes('/api/sessions/s-new/events'));
    expect(stream).toBeTruthy();
  });
  stream!.emit('snapshot', { status: { state: 'idle' } });
  await waitFor(() => expect(sessionRuntime.statuses['s-new']).toBe('working'));
  expect(sessionRuntime.feed.status).toBe('working');

  rejectPrompt(new Error('prompt rejected before 202'));
  await waitFor(() => expect(localStorage.getItem('wick-loop:draft:s-new')).toBe('hello from new'));
  expect(localStorage.getItem('wick-loop:draft-voice:s-new')).toBeNull();
  await waitFor(() => expect((screen.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('hello from new'));
  expect(toastError).toHaveBeenCalledWith('prompt rejected before 202');
  expect(sessionRuntime.statuses['s-new']).toBe('idle');
  expect(sessionRuntime.feed.items).toEqual([]);
});
it('restores the voice flag when a dictated draft fails before 202', async () => {
  setPage('/p/[project]/new', '/p/p1/new', { project: 'p1' });
  const model = {
    id: 'gemini-3.8-flash', provider: 'agy', label: 'Gemini', kind: 'chat',
    efforts: [], image_input: true, context_window: 200000,
    source: 'agy', stale: false, updated_at: 0
  };
  stubBoot([], [], [project], [model]);
  const created = { ...session, id: 's-voice', title: '' };
  vi.spyOn(api, 'createSession').mockResolvedValue(created as never);
  vi.mocked(goto).mockImplementation(async (path) => {
    setPage('/p/[project]/s/[session]', String(path), { project: 'p1', session: 's-voice' });
  });
  let rejectPrompt!: (cause: Error) => void;
  const prompt = vi.spyOn(api, 'prompt').mockImplementation(() => new Promise<undefined>((_, reject) => { rejectPrompt = reject; }));
  vi.spyOn(toast, 'error').mockImplementation(() => '' as never);
  localStorage.setItem('wick-loop:draft-voice:draft:p1', '1');
  render(Layout, { children: child });
  const box = await screen.findByLabelText('Message');
  await fireEvent.input(box, { target: { value: 'spoken from new' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(prompt).toHaveBeenCalled());
  expect(prompt).toHaveBeenCalledWith('s-voice', 'spoken from new', [], [], { async: true, voice: true });
  expect(localStorage.getItem('wick-loop:draft-voice:draft:p1')).toBeNull();
  rejectPrompt(new Error('prompt rejected before 202'));
  await waitFor(() => expect(localStorage.getItem('wick-loop:draft-voice:s-voice')).toBe('1'));
  await waitFor(() => expect(localStorage.getItem('wick-loop:draft:s-voice')).toBe('spoken from new'));
  await waitFor(() => expect((screen.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('spoken from new'));
});
it('loads an entire earlier turn in a single history request when Load earlier is clicked', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  const history = vi.spyOn(api, 'history').mockResolvedValueOnce([
    { v: 1, seq: 1, sessionId: 's1', kind: 'prompt', at: 1, data: { text: 'earlier turn' } },
    { v: 1, seq: 2, sessionId: 's1', kind: 'assistant_chunk', at: 2, data: { text: 'earlier reply' } }
  ] as never);
  render(Layout, { children: child });
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
    expect(stream).toBeTruthy();
  });
  stream!.emit('snapshot', { status: { state: 'idle' } });
  sessionRuntime.log = [
    { v: 1, seq: 3, sessionId: 's1', kind: 'prompt', at: 3, data: { text: 'current turn' } }
  ];
  await fireEvent.click(await screen.findByRole('button', { name: 'Load earlier' }));
  await waitFor(() => expect(history).toHaveBeenCalledTimes(1));
  expect(history).toHaveBeenCalledWith('s1', 3, { toTurnStart: true });
  expect(sessionRuntime.log.map((event) => event.seq)).toEqual([1, 2, 3]);
});

it('idles the composer immediately on Stop before api.cancel resolves', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  let resolveCancel!: () => void;
  const cancelApi = vi.spyOn(api, 'cancel').mockImplementation(
    () => new Promise<undefined>((resolve) => { resolveCancel = () => resolve(undefined); })
  );
  render(Layout, { children: child });
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.filter((source) => source.url.includes('/api/sessions/s1/events')).at(-1);
    expect(stream).toBeTruthy();
  });
  stream!.emit('snapshot', { status: { state: 'working' } });
  const stop = await screen.findByRole('button', { name: 'Stop' });
  await fireEvent.click(stop);
  expect(cancelApi).toHaveBeenCalledWith('s1');
  expect(sessionRuntime.feed.status).toBe('idle');
  expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull();
  resolveCancel();
  await waitFor(() => expect(sessionRuntime.statuses.s1).toBe('idle'));
});

it('renders the default App shell for an app route', async () => {
  setPage('/apps/[pluginId]', '/apps/smoke-app-default', { pluginId: 'smoke-app-default' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  render(Layout, { children: child });
  const shell = await screen.findByTestId('app-shell');
  expect(shell.getAttribute('data-layout')).toBe('default');
  expect(screen.queryByRole('button', { name: 'New session' })).toBeNull();
  expect(screen.getByRole('button', { name: 'New App Session' })).toBeTruthy();
  const settings = screen.getAllByRole('link', { name: 'App settings' });
  expect(settings.length).toBeGreaterThan(0);
  expect(settings.every((link) => link.getAttribute('href') === '/apps/smoke-app-default/settings/general')).toBe(true);
});

it('renders the custom App rail for an App with a custom layout', async () => {
  setPage('/apps/[pluginId]', '/apps/smoke-app-custom', { pluginId: 'smoke-app-custom' });
  stubBoot([appPluginFor('smoke-app-custom', 'custom')], [], [], [], [appProjectFor('smoke-app-custom', 'Smoke App Custom')]);
  render(Layout, { children: child });
  const rail = await screen.findByTestId('custom-app-rail');
  expect(rail.getAttribute('data-layout')).toBe('custom');
  expect(screen.queryByTestId('app-shell')).toBeNull();
  expect(screen.getByRole('link', { name: 'Back to Wick' }).getAttribute('href')).toBe('/');
  expect(screen.getByRole('link', { name: 'App settings' }).getAttribute('href')).toBe('/apps/smoke-app-custom/settings/general');
  expect(screen.getByRole('button', { name: 'Command palette' })).toBeTruthy();
});

it('renders App settings with the App breadcrumb and App tab links', async () => {
  setPage('/apps/[pluginId]/settings/[tab]', '/apps/smoke-app-default/settings/general', { pluginId: 'smoke-app-default', tab: 'general' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  render(Layout, { children: child });
  await screen.findByTestId('app-shell');
  expect(screen.getByRole('navigation', { name: 'App breadcrumb' }).textContent).toContain('Smoke App Default');
  expect(screen.getByRole('tab', { name: 'General' }).getAttribute('aria-selected')).toBe('true');
  expect(screen.getByRole('tab', { name: 'General' }).getAttribute('href')).toBe('/apps/smoke-app-default/settings/general');
});

it('redirects an App Project route to its App route', async () => {
  setPage('/p/[project]/s/[session]', '/p/ap1/s/as1', { project: 'ap1', session: 'as1' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  render(Layout, { children: child });
  await waitFor(() => expect(goto).toHaveBeenCalledWith('/apps/smoke-app-default/s/as1', { replaceState: true }));
});

it('routes App Session status frames by projectId without touching main sessions', async () => {
  setPage('/apps/[pluginId]/s/[session]', '/apps/smoke-app-default/s/as1', { pluginId: 'smoke-app-default', session: 'as1' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  vi.mocked(api.listSessionsPage).mockImplementation(async (query) => {
    const projectId = (query as { projectId?: string } | undefined)?.projectId;
    if (projectId === 'ap1') return { sessions: [appSession], total: 1, hasMore: false } as never;
    return { sessions: [], total: 0, hasMore: false } as never;
  });
  render(Layout, { children: child });
  await screen.findByTestId('app-shell');
  await waitFor(() => expect(screen.getAllByText('App session one').length).toBeGreaterThan(0));
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.find((source) => source.url.includes('/api/status/sessions/events'));
    expect(stream).toBeTruthy();
  });
  stream!.emit('status', { sessionId: 'as1', projectId: 'ap1', status: { state: 'working' } });
  await waitFor(() => expect(appsStore.statuses.as1).toBe('working'));
  expect(sessionRuntime.statuses.as1).toBeUndefined();
  expect(sessionRuntime.sessions.some((entry) => entry.id === 'as1')).toBe(false);
});

it('keeps regular Project status frames in the main runtime', async () => {
  setPage('/apps/[pluginId]/s/[session]', '/apps/smoke-app-default/s/as1', { pluginId: 'smoke-app-default', session: 'as1' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  vi.spyOn(globalThis, 'requestAnimationFrame').mockImplementation((callback) => {
    callback(0);
    return 1;
  });
  render(Layout, { children: child });
  await screen.findByTestId('app-shell');
  let stream: FakeEventSource | undefined;
  await waitFor(() => {
    stream = FakeEventSource.instances.find((source) => source.url.includes('/api/status/sessions/events'));
    expect(stream).toBeTruthy();
  });
  stream!.emit('status', { sessionId: 's2', projectId: 'p2', status: { state: 'working' } });
  await waitFor(() => expect(sessionRuntime.statuses.s2).toBe('working'));
  expect(appsStore.statuses.s2).toBeUndefined();
});

it('shows the Apps load error instead of an endless loading state', async () => {
  setPage('/apps/[pluginId]', '/apps/smoke-app-default', { pluginId: 'smoke-app-default' });
  stubBoot([appPluginFor()], [], [], [], []);
  vi.spyOn(api, 'listApps').mockRejectedValue(new Error('boom'));
  render(Layout, { children: child });
  await screen.findByText('Could not load Apps: boom');
  expect(screen.queryByText('Loading app…')).toBeNull();
});

it('redirects a direct App Project URL to the App route during boot', async () => {
  setPage('/p/[project]', '/p/ap1', { project: 'ap1' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  render(Layout, { children: child });
  await waitFor(() => expect(goto).toHaveBeenCalledWith('/apps/smoke-app-default', { replaceState: true }));
  expect(vi.mocked(goto).mock.calls.some(([target]) => String(target).startsWith('/p/'))).toBe(false);
});

it('opens the App navigation drawer on mobile', async () => {
  setPage('/apps/[pluginId]', '/apps/smoke-app-default', { pluginId: 'smoke-app-default' });
  stubBoot([appPluginFor()], [], [], [], [appProjectFor()]);
  render(Layout, { children: child });
  await screen.findByTestId('app-shell');
  expect(screen.queryByRole('complementary', { name: 'App navigation' })).toBeNull();
  const open = document.querySelector('button[aria-label="Open App navigation"]') as HTMLButtonElement;
  expect(open).toBeTruthy();
  await fireEvent.click(open);
  const drawer = document.querySelector('aside[aria-label="App navigation"]') as HTMLElement;
  expect(drawer).toBeTruthy();
  expect(within(drawer).getByText('App Sessions')).toBeTruthy();
  expect(drawer.querySelector('button[aria-label="New App Session"]')).toBeTruthy();
  const close = document.querySelector('button[aria-label="Close App navigation"]') as HTMLButtonElement;
  await fireEvent.click(close);
  await waitFor(() => expect(document.querySelector('aside[aria-label="App navigation"]')).toBeNull());
});

it('shows Apps in the Settings menu for mobile navigation', async () => {
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false), appPluginFor()], [], [project], [], [appProjectFor()]);
  render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByLabelText('Settings').some((el) => el.classList.contains('sm:size-9'))).toBe(true));
  const settingsButton = screen.getAllByLabelText('Settings').find((el) => el.classList.contains('sm:size-9')) as HTMLButtonElement;
  await waitFor(() => expect(appsStore.apps.length).toBe(1));
  await fireEvent.click(settingsButton);
  const menu = await screen.findByLabelText('Settings menu');
  expect(within(menu).getByRole('link', { name: /Smoke App Default/ }).getAttribute('href')).toBe('/apps/smoke-app-default');
});

it('keeps overflow-x-clip on the shell and places SessionFind and SessionDialog outside main', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session]);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(screen.getAllByText('Session one').length).toBeGreaterThan(0));
  const main = view.container.querySelector('main')!;
  expect(main.parentElement?.className).toContain('overflow-x-clip');
  await fireEvent.keyDown(window, { key: 'f', ctrlKey: true });
  const findEl = await screen.findByTestId('session-find');
  expect(main.contains(findEl)).toBe(false);
  await fireEvent.click(screen.getByLabelText('Open context details'));
  const dialog = await screen.findByRole('dialog');
  expect(main.contains(dialog)).toBe(false);
});

function afterNavigateCallback() {
  const callback = vi.mocked(afterNavigate).mock.calls.at(-1)?.[0];
  expect(callback).toBeTruthy();
  return callback as unknown as (navigation: never) => void;
}

function beforeNavigateCallback() {
  const callback = vi.mocked(beforeNavigate).mock.calls.at(-1)?.[0];
  expect(callback).toBeTruthy();
  return callback as unknown as (navigation: never) => void;
}

it('computes direction in beforeNavigate so the transition uses the new direction after route updates', async () => {
  window.history.replaceState({}, '');
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false), entry('plugin.status', false)]);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Usage is disabled'));
  const before = beforeNavigateCallback();
  const after = afterNavigateCallback();
  after({ type: 'enter', from: null, to: { route: { id: '/usage' } } } as never);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  const held = holdAnimations();
  before({ type: 'goto', from: { route: { id: '/usage' } }, to: { route: { id: '/status' } } } as never);
  setPage('/status', '/status');
  await waitFor(() => expect(stage.children.length).toBe(2));
  after({ type: 'goto', from: { route: { id: '/usage' } }, to: { route: { id: '/status' } } } as never);
  const forward = stage.children[1] as HTMLElement;
  expect(forward.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Status is disabled');
  await waitFor(() => expect(held.some((a) => a.target === forward)).toBe(true));
  expect(JSON.stringify(held.find((a) => a.target === forward)!.keyframes)).toContain('translateX(14.00px)');
  finishHeld(held);
  await waitFor(() => expect(stage.children.length).toBe(1));
  held.length = 0;
  window.history.replaceState({ ...(window.history.state as object), navIndex: 0 }, '');
  const current = stage.firstElementChild as HTMLElement;
  before({ type: 'popstate', delta: -1, from: { route: { id: '/status' } }, to: { route: { id: '/usage' } } } as never);
  setPage('/usage', '/usage');
  await waitFor(() => expect(stage.children.length).toBe(2));
  after({ type: 'popstate', delta: -1, from: { route: { id: '/status' } }, to: { route: { id: '/usage' } } } as never);
  const back = stage.children[1] as HTMLElement;
  expect(back.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Usage is disabled');
  await waitFor(() => expect(held.some((a) => a.target === back)).toBe(true));
  expect(JSON.stringify(held.find((a) => a.target === back)!.keyframes)).toContain('translateX(-14.00px)');
  finishHeld(held);
});

it('swaps route views horizontally and marks the departing layer inert and unclickable', async () => {
  window.history.replaceState({}, '');
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false), entry('plugin.status', false)]);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Usage is disabled'));
  const navigate = afterNavigateCallback();
  navigate({ type: 'enter', from: null, to: { route: { id: '/usage' } } } as never);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  expect(stage).toBeTruthy();
  expect(stage.className).toContain('grid');
  const first = stage.firstElementChild as HTMLElement;
  const held = holdAnimations();
  setPage('/status', '/status');
  navigate({ type: 'goto', from: { route: { id: '/usage' } }, to: { route: { id: '/status' } } } as never);
  await waitFor(() => expect(stage.children.length).toBe(2));
  const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
  const anim = held.find((a) => a.target === incoming)!;
  expect(JSON.stringify(anim.keyframes)).toContain('translateX(14.00px)');
  expect(Number(anim.options.duration)).toBe(240);
  const exit = held.find((a) => a.target === first && Number(a.options.duration) === 170);
  expect(exit).toBeTruthy();
  expect(first.inert).toBe(true);
  expect(first.style.pointerEvents).toBe('none');
  expect(incoming.inert).not.toBe(true);
  expect(incoming.style.pointerEvents).not.toBe('none');
  finishHeld(held);
  await waitFor(() => expect(stage.children.length).toBe(1));
  expect(stage.firstElementChild).toBe(incoming);

  window.history.replaceState({ ...(window.history.state as object), navIndex: 0 }, '');
  held.length = 0;
  setPage('/usage', '/usage');
  navigate({ type: 'popstate', delta: -1, from: { route: { id: '/status' } }, to: { route: { id: '/usage' } } } as never);
  await waitFor(() => expect(stage.children.length).toBe(2));
  const back = Array.from(stage.children).find((el) => el !== incoming) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === back)).toBe(true));
  const backEntry = held.find((a) => a.target === back)!;
  expect(JSON.stringify(backEntry.keyframes)).toContain('translateX(-14.00px)');
  expect(incoming.inert).toBe(true);
  expect(incoming.style.pointerEvents).toBe('none');
  finishHeld(held);
  await waitFor(() => expect(stage.children.length).toBe(1));
});

it('falls back to viewDepth for popstate when history state has no navIndex', async () => {
  window.history.replaceState({}, '');
  setPage('/skills/[name]', '/p/p1/skills/web-ui', { project: 'p1', name: 'web-ui' });
  const boot = stubBoot([entry('plugin.skills', false)], [], [project]);
  vi.spyOn(api, 'listSkills').mockResolvedValue([] as never);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Skills are disabled'));
  expect(boot).toHaveBeenCalled();
  const navigate = afterNavigateCallback();
  navigate({ type: 'enter', from: null, to: { route: { id: '/skills/[name]' } } } as never);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  const first = stage.firstElementChild as HTMLElement;
  const held = holdAnimations();
  window.history.replaceState({}, '');
  setPage('/usage', '/usage');
  navigate({ type: 'popstate', delta: -1, from: { route: { id: '/skills/[name]' } }, to: { route: { id: '/usage' } } } as never);
  await waitFor(() => expect(stage.children.length).toBe(2));
  const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
  const anim = held.find((a) => a.target === incoming)!;
  expect(JSON.stringify(anim.keyframes)).toContain('translateX(-14.00px)');
  expect(first.inert).toBe(true);
  expect(first.style.pointerEvents).toBe('none');
  finishHeld(held);
});

it('uses viewDepth direction for non-popstate navigation to a parent view', async () => {
  window.history.replaceState({}, '');
  setPage('/skills/[name]', '/p/p1/skills/web-ui', { project: 'p1', name: 'web-ui' });
  stubBoot([entry('plugin.skills', false)], [], [project]);
  vi.spyOn(api, 'listSkills').mockResolvedValue([] as never);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Skills are disabled'));
  const before = beforeNavigateCallback();
  const after = afterNavigateCallback();
  after({ type: 'enter', from: null, to: { route: { id: '/skills/[name]' } } } as never);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  const first = stage.firstElementChild as HTMLElement;
  const held = holdAnimations();
  before({ type: 'goto', from: { route: { id: '/skills/[name]' } }, to: { route: { id: '/skills' } } } as never);
  setPage('/skills', '/skills', { project: 'p1' });
  await waitFor(() => expect(stage.children.length).toBe(2));
  after({ type: 'goto', from: { route: { id: '/skills/[name]' } }, to: { route: { id: '/skills' } } } as never);
  const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
  expect(JSON.stringify(held.find((a) => a.target === incoming)!.keyframes)).toContain('translateX(-14.00px)');
  expect(first.inert).toBe(true);
  expect(first.style.pointerEvents).toBe('none');
  finishHeld(held);
});

it('preserves navIndex across reload so Back keeps the reverse direction', async () => {
  window.history.replaceState({}, '');
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false), entry('plugin.status', false)]);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Usage is disabled'));
  const navigate = afterNavigateCallback();
  navigate({ type: 'enter', from: null, to: { route: { id: '/usage' } } } as never);
  expect(window.history.state.navIndex).toBe(0);
  navigate({ type: 'goto', from: { route: { id: '/usage' } }, to: { route: { id: '/status' } } } as never);
  setPage('/status', '/status');
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Status is disabled'));
  expect(window.history.state.navIndex).toBe(1);
  navigate({ type: 'enter', from: null, to: { route: { id: '/status' } } } as never);
  expect(window.history.state.navIndex).toBe(1);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  const first = stage.firstElementChild as HTMLElement;
  const held = holdAnimations();
  window.history.replaceState({ ...(window.history.state as object), navIndex: 0 }, '');
  setPage('/usage', '/usage');
  navigate({ type: 'popstate', delta: -1, from: { route: { id: '/status' } }, to: { route: { id: '/usage' } } } as never);
  await waitFor(() => expect(stage.children.length).toBe(2));
  const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
  expect(JSON.stringify(held.find((a) => a.target === incoming)!.keyframes)).toContain('translateX(-14.00px)');
  expect(first.inert).toBe(true);
  expect(first.style.pointerEvents).toBe('none');
  finishHeld(held);
});

it('animates global settings routes only on the route stage', async () => {
  window.history.replaceState({}, '');
  setPage('/usage', '/usage');
  stubBoot([entry('plugin.usage', false), entry('plugin.status', false)]);
  const view = render(Layout, { children: child });
  await waitFor(() => expect(view.container.querySelector('wick-empty-state')?.getAttribute('title')).toBe('Usage is disabled'));
  const navigate = afterNavigateCallback();
  navigate({ type: 'enter', from: null, to: { route: { id: '/usage' } } } as never);
  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  const first = stage.firstElementChild as HTMLElement;
  const held = holdAnimations();
  setPage('/status', '/status');
  navigate({ type: 'goto', from: { route: { id: '/usage' } }, to: { route: { id: '/status' } } } as never);
  await waitFor(() => expect(stage.children.length).toBe(2));
  const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
  await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
  expect(JSON.stringify(held.find((a) => a.target === incoming)!.keyframes)).toContain('translateX(14.00px)');
  expect(held.filter((a) => Number(a.options.duration) === 240).length).toBe(1);
  expect(held.some((a) => a.target !== incoming && incoming.contains(a.target))).toBe(false);
  finishHeld(held);
});

it('removes the first-paint boot screen once the shell mounts', async () => {
  setPage('/usage', '/usage');
  stubBoot([]);
  document.body.insertAdjacentHTML('beforeend', '<div id="wick-boot"><span>Wick</span></div>');
  render(Layout, { children: child });
  await waitFor(() => expect(document.getElementById('wick-boot')).toBeNull());
});

it('shows one workspace skeleton while boot data loads and removes it once loaded', async () => {
  setPage('/p/[project]/s/[session]', '/p/p1/s/s1', { project: 'p1', session: 's1' });
  stubBoot([], [session], [project]);
  let resolveProjects!: (projects: typeof project[]) => void;
  vi.mocked(api.listProjects).mockReturnValue(new Promise((resolve) => { resolveProjects = resolve; }) as never);
  const view = render(Layout, { children: child });

  const stage = view.container.querySelector('main > .ui-mobile-stage') as HTMLElement;
  expect(screen.getByRole('status', { name: 'Loading workspace' })).toBeTruthy();
  expect(stage.children.length).toBe(1);
  expect(screen.queryByText('No Session selected.')).toBeNull();
  resolveProjects([project]);
  await waitFor(() => expect(screen.queryByRole('status', { name: 'Loading workspace' })).toBeNull());
  expect(stage.children.length).toBe(1);
});

it('gives the global Skills screen a screen-level scroll container', async () => {
  setPage('/skills', '/skills');
  stubBoot([entry('plugin.skills', true)]);
  vi.spyOn(api, 'listSkills').mockResolvedValue([] as never);
  render(Layout, { children: child });
  const scroller = await screen.findByTestId('skills-scroll');
  expect(scroller.className).toContain('overflow-y-auto');
  expect(scroller.closest('main')).toBeTruthy();
  await waitFor(() => expect(scroller.querySelector('section')).toBeTruthy());
});
