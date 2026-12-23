import { render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import ProjectPage from './ProjectPage.svelte';
import { finishHeld, holdAnimations } from '../../test-motion';

vi.mock('$lib/api', () => ({
  api: {
    listSkills: vi.fn(async () => []),
    getProjectRules: vi.fn(async () => ({ text: '' })),
    listMcpServers: vi.fn(async () => []),
    listCraft: vi.fn(async () => [])
  }
}));

const project = { id: 'p', name: 'Pi', root: '/p', tools: [] };
const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.skills', true), pluginEntry('plugin.craft', true)];
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.clearAllMocks();
});

it('renders the five Project settings tabs and marks the one the URL names', async () => {
  render(ProjectPage, { project, tab: 'rules' });
  expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
    'General',
    'Rules',
    'Tools',
    'Env',
    'Skills'
  ]);
  expect(screen.getByRole('tab', { name: 'Rules' }).getAttribute('aria-selected')).toBe('true');
  expect(screen.getByRole('tab', { name: 'General' }).getAttribute('href')).toBe('/p/p/project/general');
  expect(await screen.findByLabelText('Project rules')).toBeTruthy();
});

it('shows the Skills view on the Skills tab', async () => {
  render(ProjectPage, { project, tab: 'skills' });
  expect(await screen.findByText('This project (0)')).toBeTruthy();
});

it('puts the Session list on the Sessions tab without a settings tab bar', () => {
  const children = createRawSnippet(() => ({ render: () => '<p>the session list</p>' }));
  render(ProjectPage, { project, tab: 'sessions', children });
  expect(screen.getByText('the session list')).toBeTruthy();
  expect(screen.queryByRole('tab')).toBeNull();
});

it('offers a Project/Global scope switch without a back chevron', () => {
  render(ProjectPage, { project, tab: 'general' });
  expect(screen.queryByLabelText('Back to Sessions')).toBeNull();
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.querySelector('a[aria-current="page"]')?.textContent?.trim()).toBe('Local · Pi');
  expect(scope.querySelectorAll('a')[1]?.getAttribute('href')).toBe('/settings');
});

it('keeps every tab a 44px-wide, 44px-tall target and fades the strip at its right edge', () => {
  render(ProjectPage, { project, tab: 'general' });
  const env = screen.getByRole('tab', { name: 'Env' });
  expect(env.className).toContain('min-w-11');
  expect(env.className).toContain('min-h-11');
  expect(env.className).toContain('justify-center');
  const strip = screen.getByRole('tablist');
  expect(strip.className).toContain('overflow-x-auto');
  expect(strip.className).toContain('mask-image');
});

it('shows a disabled empty state and skips listSkills when plugin.skills is disabled', () => {
  pluginStore.plugins = [pluginEntry('plugin.skills', false), pluginEntry('plugin.craft', true)];
  const listSkills = vi.spyOn(api, 'listSkills');
  const view = render(ProjectPage, { project, tab: 'skills' });
  const empty = view.container.querySelector('wick-empty-state');
  expect(empty?.getAttribute('title')).toBe('Skills are disabled');
  expect(listSkills).not.toHaveBeenCalled();
});

it('hides Craft apps and skips listCraft when plugin.craft is disabled', async () => {
  pluginStore.plugins = [pluginEntry('plugin.skills', true), pluginEntry('plugin.craft', false)];
  const listCraft = vi.spyOn(api, 'listCraft');
  const view = render(ProjectPage, { project, tab: 'mcp' });
  const empty = Array.from(view.container.querySelectorAll('wick-empty-state'))
    .find((node) => node.getAttribute('title') === 'Craft apps are disabled');
  expect(empty).toBeTruthy();
  await waitFor(() => expect(api.listMcpServers).toHaveBeenCalledWith('p'));
  expect(listCraft).not.toHaveBeenCalled();
})

it('links App settings tabs under the App route and shows the App breadcrumb', () => {
  const app = { ...project, kind: 'app', appPluginId: 'smoke-app-default' };
  render(ProjectPage, {
    project: app as never,
    tab: 'general',
    backHref: '/apps/smoke-app-default',
    backLabel: 'Smoke App Default',
    hrefBase: '/apps/smoke-app-default/settings'
  });
  const crumb = screen.getByRole('navigation', { name: 'App breadcrumb' });
  expect(crumb.textContent).toContain('Smoke App Default');
  expect(crumb.querySelector('a')?.getAttribute('href')).toBe('/apps/smoke-app-default');
  expect(screen.getByRole('tab', { name: 'General' }).getAttribute('href')).toBe('/apps/smoke-app-default/settings/general');
  expect(screen.getByRole('tab', { name: 'Secrets' }).getAttribute('href')).toBe('/apps/smoke-app-default/settings/secrets');
});

it('slides tab panels horizontally and blocks the departing panel', async () => {
  const view = render(ProjectPage, { project, tab: 'general' });
  const stage = view.container.querySelector('.ui-mobile-stage');
  expect(stage).toBeTruthy();
  const held = holdAnimations();
  await view.rerender({ project, tab: 'rules' });
  await waitFor(() => expect(stage!.children.length).toBe(2));
  const incoming = held.find((a) => JSON.stringify(a.keyframes).includes('translateX(14.00px)'));
  expect(incoming).toBeTruthy();
  expect(Number(incoming!.options.duration)).toBe(180);
  expect(held.some((a) => a.target === stage!.firstElementChild && Number(a.options.duration) === 170)).toBe(true);
  const outgoing = stage!.firstElementChild as HTMLElement;
  expect(outgoing.inert).toBe(true);
  expect(outgoing.style.pointerEvents).toBe('none');
  const entering = stage!.lastElementChild as HTMLElement;
  expect(entering.inert).not.toBe(true);
  expect(entering.style.pointerEvents).not.toBe('none');
  finishHeld(held);
  await waitFor(() => expect(stage!.children.length).toBe(1));
  held.length = 0;
  await view.rerender({ project, tab: 'general' });
  await waitFor(() => expect(stage!.children.length).toBe(2));
  expect(held.some((a) => JSON.stringify(a.keyframes).includes('translateX(-14.00px)'))).toBe(true);
  expect((stage!.firstElementChild as HTMLElement).inert).toBe(true);
  expect((stage!.firstElementChild as HTMLElement).style.pointerEvents).toBe('none');
  finishHeld(held);
});

it('restores the active panel when a tab reversal interrupts the transition', async () => {
  const view = render(ProjectPage, { project, tab: 'general' });
  const stage = view.container.querySelector('.ui-mobile-stage') as HTMLElement;
  const held = holdAnimations();
  await view.rerender({ project, tab: 'rules' });
  await waitFor(() => expect(stage.children.length).toBe(2));
  await view.rerender({ project, tab: 'general' });
  await waitFor(() => {
    expect(stage.children.length).toBeGreaterThanOrEqual(2);
    const active = Array.from(stage.children).filter((el) => !(el as HTMLElement).inert && (el as HTMLElement).style.pointerEvents !== 'none');
    expect(active.length).toBe(1);
    expect(active[0].textContent).toContain('Root folder');
  });
  finishHeld(held);
});
