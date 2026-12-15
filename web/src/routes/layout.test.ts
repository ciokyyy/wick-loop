import { render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pollBuilds } from '$lib/buildPoll';
import { pluginStore } from '$lib/plugins/store.svelte';
import Layout from './+layout.svelte';

const pageState = vi.hoisted(() => ({
  page: {
    route: { id: '/usage' },
    params: {} as Record<string, string | undefined>,
    url: new URL('http://localhost/usage')
  }
}));

vi.mock('$app/state', () => ({ page: pageState.page }));
vi.mock('$app/navigation', () => ({
  goto: vi.fn(async () => {}),
  beforeNavigate: vi.fn()
}));
vi.mock('$lib/notify', () => ({
  playAlert: vi.fn(),
  registerWorker: vi.fn(async () => {}),
  reportVisible: vi.fn(),
  unlockSound: vi.fn()
}));
vi.mock('$lib/buildPoll', () => ({ pollBuilds: vi.fn(() => vi.fn()) }));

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

class FakeEventSource {
  onmessage: ((message: MessageEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  addEventListener() {}
  close() {}
}

function setPage(id: string, url: string, params: Record<string, string | undefined> = {}) {
  pageState.page.route.id = id;
  pageState.page.params = params;
  pageState.page.url = new URL(`http://localhost${url}`);
}

function stubBoot(plugins: PluginStatusDto[] | Promise<PluginStatusDto[]>, sessions: unknown[] = []) {
  const listPlugins = vi.spyOn(api, 'listPlugins').mockReturnValue(
    (Array.isArray(plugins) ? Promise.resolve(plugins) : plugins) as never
  );
  vi.spyOn(api, 'listProjects').mockResolvedValue((sessions.length ? [project] : []) as never);
  vi.spyOn(api, 'listSessions').mockResolvedValue(sessions as never);
  vi.spyOn(api, 'listModels').mockResolvedValue([] as never);
  vi.spyOn(api, 'getSettings').mockResolvedValue(settings as never);
  return listPlugins;
}

const emptyState = (view: { container: HTMLElement }) =>
  view.container.querySelector('wick-empty-state');

beforeEach(() => {
  vi.stubGlobal('EventSource', FakeEventSource);
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    addEventListener() {},
    removeEventListener() {}
  }));
  localStorage.setItem('wick.sidebar', 'closed');
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.clearAllMocks();
  localStorage.clear();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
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
