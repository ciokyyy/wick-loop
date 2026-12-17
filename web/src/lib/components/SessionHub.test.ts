import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import Layout from '@lucide/svelte/icons/layout';
import SessionHub from './SessionHub.svelte';

const editor = {
  id: 'wickslate',
  pluginId: 'wickslate',
  externalPluginId: 'wickslate',
  entry: 'ui/entry.js',
  order: 15,
  title: 'Editor',
  icon: Layout
};

const tabs = [
  { id: 'core.context', title: 'Context' },
  { id: 'core.files', title: 'Files' },
  { id: 'core.spec', title: 'Spec' },
  { id: 'core.cache', title: 'Cache' },
  { id: editor.id, title: editor.title, panel: editor }
];

it('renders grouped Session pages, Pages and Settings with context details and no Design row', () => {
  render(SessionHub, {
    projectName: 'emberloop-rs',
    tabs,
    activeId: 'core.hub',
    used: 82000,
    contextSize: 200000,
    usageEnabled: true,
    statusEnabled: true,
    onselect: vi.fn()
  });
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  expect(within(nav).getByText('emberloop-rs')).toBeTruthy();
  expect(within(nav).getByText('Session pages')).toBeTruthy();
  expect(within(nav).getByText('Pages')).toBeTruthy();
  expect(within(nav).getByText('Settings & options')).toBeTruthy();
  expect(within(nav).getByRole('button', { name: /Context/ }).textContent).toContain('41% · 82k / 200k tokens');
  expect(within(nav).getByRole('button', { name: /Editor/ })).toBeTruthy();
  expect(within(nav).queryByRole('button', { name: /Design/ })).toBeNull();
  expect(within(nav).getByRole('button', { name: /^Session/ }).getAttribute('aria-current')).toBe('page');
});

it('routes every sidebar row and button to its callback', async () => {
  const onselect = vi.fn();
  const onnavigate = vi.fn();
  const onproject = vi.fn();
  const onnew = vi.fn();
  const onpalette = vi.fn();
  render(SessionHub, {
    projectName: 'emberloop-rs',
    tabs,
    activeId: 'core.hub',
    usageEnabled: true,
    statusEnabled: true,
    onselect,
    onnavigate,
    onproject,
    onnew,
    onpalette
  });
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  const click = (name: string | RegExp) => fireEvent.click(within(nav).getByRole('button', { name }));

  await click(/^Session/);
  await click(/^Context/);
  await click(/^Editor/);
  expect(onselect.mock.calls).toEqual([['session'], ['core.context'], [editor.id]]);

  await click(/^Prompts/);
  await click(/^Skills/);
  await click(/^Plugins/);
  expect(onnavigate.mock.calls).toEqual([['prompts'], ['skills'], ['plugins']]);

  await click(/^Project settings/);
  expect(onproject).toHaveBeenCalledTimes(1);

  await click(/^Preferences/);
  await click(/^Providers/);
  await click(/^Usage/);
  await click(/^Status/);
  expect(onnavigate.mock.calls.slice(3)).toEqual([['settings'], ['providers'], ['usage'], ['status']]);

  await click(/^New session/);
  expect(onnew).toHaveBeenCalledTimes(1);

  await click('Jump to a page or setting');
  expect(onpalette).toHaveBeenCalledTimes(1);
});

it('hides Usage and Status when their plugins are disabled', () => {
  render(SessionHub, {
    projectName: 'emberloop-rs',
    tabs,
    activeId: 'core.hub',
    usageEnabled: false,
    statusEnabled: false,
    onselect: vi.fn()
  });
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  expect(within(nav).queryByRole('button', { name: 'Usage' })).toBeNull();
  expect(within(nav).queryByRole('button', { name: 'Status' })).toBeNull();
  expect(within(nav).getByRole('button', { name: /^Providers/ })).toBeTruthy();
});
