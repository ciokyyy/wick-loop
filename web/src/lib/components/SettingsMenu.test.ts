import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import SettingsMenu from './SettingsMenu.svelte';

const props = {
  onsettings: vi.fn(),
  onproject: vi.fn(),
  oneditor: vi.fn(),
  ondocs: vi.fn(),
  onprompts: vi.fn(),
  onskills: vi.fn(),
  onplugins: vi.fn(),
  onproviders: vi.fn(),
  onusage: vi.fn(),
  onstatus: vi.fn(),
  onpalette: vi.fn(),
  projectName: 'emberloop-rs'
};

const entry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.clearAllMocks();
});

async function openMenu() {
  await fireEvent.click(screen.getByLabelText('Settings'));
  return screen.getByRole('navigation', { name: 'Menu' });
}

it('hides Usage and Status when their plugins are disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', false), entry('plugin.status', false)];
  render(SettingsMenu, props);
  const nav = await openMenu();
  expect(within(nav).queryByRole('button', { name: 'Usage' })).toBeNull();
  expect(within(nav).queryByRole('button', { name: 'Status' })).toBeNull();
  expect(within(nav).getByRole('button', { name: 'Providers' })).toBeTruthy();
});

it('shows Usage and Status when their plugins are enabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [entry('plugin.usage', true), entry('plugin.status', true)];
  render(SettingsMenu, props);
  const nav = await openMenu();
  expect(within(nav).getByRole('button', { name: 'Usage' })).toBeTruthy();
  const status = within(nav).getByRole('button', { name: 'Status' });
  expect(status.innerHTML).toContain('bg-status-done-strong');
});

it('renders the shared workspace shell, sections, and no session-only rows', async () => {
  render(SettingsMenu, props);
  const nav = await openMenu();
  const aside = nav.closest('aside');
  expect(aside?.getAttribute('aria-label')).toBe('Settings menu');
  expect(aside?.className).not.toContain('inset-0');
  expect(aside?.querySelector('header')).toBeNull();
  expect(within(nav).queryByText('Menu')).toBeNull();
  expect(within(nav).queryByRole('button', { name: 'Back' })).toBeNull();
  expect(within(nav).getByText('emberloop-rs')).toBeTruthy();
  expect(nav.querySelector('span[aria-hidden="true"].bg-brand')?.textContent).toBe('E');
  expect(within(nav).getByText('Project workspace')).toBeTruthy();
  expect(within(nav).getByRole('button', { name: 'Jump to a page or setting' }).textContent).toContain('⌘K');
  for (const heading of ['Project', 'Pages', 'Settings & options', 'Commands']) {
    expect(within(nav).getByRole('heading', { name: heading })).toBeTruthy();
  }
  for (const title of ['Project settings', 'Editor', 'Docs', 'Prompts', 'Skills', 'Plugins', 'Settings', 'Providers', 'Usage', 'Status', 'Commands']) {
    expect(within(nav).getByRole('button', { name: new RegExp(`^${title}`) })).toBeTruthy();
  }
  for (const title of ['Session', 'Context', 'Files', 'Spec', 'Cache', 'New session']) {
    expect(within(nav).queryByRole('button', { name: new RegExp(`^${title}`) })).toBeNull();
  }
});

it('opens the project workspace from its card', async () => {
  render(SettingsMenu, props);
  const nav = await openMenu();
  await fireEvent.click(within(nav).getByText('Project workspace').closest('button')!);
  expect(props.onproject).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
});

it('opens the command palette from the search row', async () => {
  render(SettingsMenu, props);
  const nav = await openMenu();
  await fireEvent.click(within(nav).getByRole('button', { name: 'Jump to a page or setting' }));
  expect(props.onpalette).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
});

it('routes every project-scoped row to its callback and closes the sheet', async () => {
  render(SettingsMenu, props);
  for (const [name, call] of [
    ['Project settings', props.onproject],
    ['Editor', props.oneditor],
    ['Docs', props.ondocs],
    ['Prompts', props.onprompts],
    ['Skills', props.onskills],
    ['Plugins', props.onplugins],
    ['Settings', props.onsettings],
    ['Providers', props.onproviders],
    ['Usage', props.onusage],
    ['Status', props.onstatus],
    ['Commands', props.onpalette]
  ] as const) {
    let nav = screen.queryByRole('navigation', { name: 'Menu' });
    if (!nav) nav = await openMenu();
    await fireEvent.click(within(nav).getByRole('button', { name: new RegExp(`^${name}`) }));
    expect(call).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  }
});

it('uses the shared orange active geometry on the active row', async () => {
  render(SettingsMenu, { ...props, active: 'project' });
  const nav = await openMenu();
  const project = within(nav).getByRole('button', { name: /^Project settings/ });
  expect(project.getAttribute('aria-current')).toBe('page');
  expect(project.className).toContain('min-h-11');
  expect(project.className).toContain('rounded-xl');
  expect(project.className).toContain('border-brand/35');
  expect(project.className).toContain('bg-surface-raised');
  expect(project.innerHTML).toContain('bg-brand/15');
  expect(project.innerHTML).toContain('text-accent-local-fg');
  const settings = within(nav).getByRole('button', { name: 'Settings' });
  expect(settings.getAttribute('aria-current')).toBeNull();
  expect(settings.className).not.toContain('border-brand/35');
});

it('disables Editor and Docs with a short reason when unavailable', async () => {
  render(SettingsMenu, { ...props, editorDisabledReason: 'No session yet', docsDisabledReason: 'No session yet' });
  const nav = await openMenu();
  const editor = within(nav).getByRole('button', { name: /^Editor/ }) as HTMLButtonElement;
  const docs = within(nav).getByRole('button', { name: /^Docs/ }) as HTMLButtonElement;
  expect(editor.disabled).toBe(true);
  expect(docs.disabled).toBe(true);
  expect(within(nav).getAllByText('No session yet')).toHaveLength(2);
  await fireEvent.click(editor);
  await fireEvent.click(docs);
  expect(props.oneditor).not.toHaveBeenCalled();
  expect(props.ondocs).not.toHaveBeenCalled();
});

it('toggles the sheet closed from the gear button and Escape', async () => {
  render(SettingsMenu, props);
  const gear = screen.getByLabelText('Settings');
  await fireEvent.click(gear);
  expect(screen.getByRole('navigation', { name: 'Menu' })).toBeTruthy();
  expect(gear.getAttribute('aria-expanded')).toBe('true');
  await fireEvent.click(gear);
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  expect(gear.getAttribute('aria-expanded')).toBe('false');
  await fireEvent.click(gear);
  await fireEvent.keyDown(window, { key: 'Escape' });
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
});

it('closes the sheet from its backdrop', async () => {
  render(SettingsMenu, props);
  await openMenu();
  const backdrop = screen.getAllByRole('button', { name: 'Close settings menu' })[0];
  expect(backdrop.className).toContain('fixed inset-0');
  await fireEvent.click(backdrop);
  await waitFor(() => expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull());
});

it('shows a visible close button inside the mobile sheet', async () => {
  render(SettingsMenu, props);
  await openMenu();
  const inside = screen.getAllByRole('button', { name: 'Close settings menu' }).at(-1);
  expect(inside?.parentElement?.className).toContain('sm:hidden');
  await fireEvent.click(inside!);
  await waitFor(() => expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull());
});
