import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import ProjectBar from './ProjectBar.svelte';

const base = {
  onnew: vi.fn(),
  onnewproject: vi.fn(),
  onselectproject: vi.fn(),
  onsettings: vi.fn(),
  onstatus: vi.fn(),
  onproviders: vi.fn(),
  onusage: vi.fn()
};

it('names the Project in the header select instead of a brand heading', () => {
  render(ProjectBar, {
    ...base,
    projects: [
      { id: 'p', name: 'Pi', root: '/p', tools: [] },
      { id: 'q', name: 'Other', root: '/q', tools: [] }
    ],
    projectId: 'p',
  });
  expect(screen.queryByText('Wick')).toBeNull();
  expect(screen.getByRole('combobox').textContent).toContain('Pi');
});

it('opens the Settings sheet with the shared project sections and rows', async () => {
  const onproject = vi.fn();
  const onsettings = vi.fn();
  const onproviders = vi.fn();
  const onusage = vi.fn();
  const onstatus = vi.fn();
  const oneditor = vi.fn();
  const onissues = vi.fn();
  const onprompts = vi.fn();
  const onskills = vi.fn();
  const onplugins = vi.fn();
  const onpalette = vi.fn();
  render(ProjectBar, {
    ...base,
    onproject,
    onsettings,
    onproviders,
    onusage,
    onstatus,
    oneditor,
    onissues,
    onprompts,
    onskills,
    onplugins,
    onpalette,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  const open = () => fireEvent.click(screen.getByLabelText('Settings'));
  await open();
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  expect(within(nav).getByText('P')).toBeTruthy();
  expect(within(nav).getByText('Project workspace')).toBeTruthy();
  expect(within(nav).getByRole('button', { name: 'Jump to a page or setting' })).toBeTruthy();
  expect(within(nav).queryByText('Project · P')).toBeNull();
  expect(within(nav).queryByText('Global')).toBeNull();
  for (const name of ['Project settings', 'Editor', 'Issues', 'Prompts', 'Skills', 'Plugins', 'Settings', 'Providers', 'Usage', 'Status', 'Commands']) {
    expect(within(nav).getByRole('button', { name: new RegExp(`^${name}`) })).toBeTruthy();
  }
  await fireEvent.keyDown(window, { key: 'Escape' });
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  for (const [name, call] of [
    ['Project settings', onproject],
    ['Editor', oneditor],
    ['Issues', onissues],
    ['Prompts', onprompts],
    ['Skills', onskills],
    ['Plugins', onplugins],
    ['Settings', onsettings],
    ['Providers', onproviders],
    ['Usage', onusage],
    ['Status', onstatus],
    ['Commands', onpalette]
  ] as const) {
    if (!screen.queryByRole('navigation', { name: 'Menu' })) await open();
    await fireEvent.click(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: new RegExp(`^${name}`) }));
    expect(call).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  }
});

it('marks the Project settings row while a Project tab is open', async () => {
  render(ProjectBar, {
    ...base,
    onproject: vi.fn(),
    active: 'project',
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  await fireEvent.click(screen.getByLabelText('Settings'));
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  const project = within(nav).getByRole('button', { name: /^Project settings/ });
  expect(project.getAttribute('aria-current')).toBe('page');
  expect(project.className).toContain('border-brand/35');
  expect(project.className).toContain('bg-surface-raised');
  expect(within(nav).getByRole('button', { name: 'Settings' }).getAttribute('aria-current')).toBeNull();
});

it('tells Projects with the same name apart by root in the switcher', async () => {
  render(ProjectBar, {
    ...base,
    projects: [
      { id: 'a', name: 'edge-sync', root: '/one/edge-sync', tools: [] },
      { id: 'b', name: 'edge-sync', root: '/two/edge-sync', tools: [] }
    ],
    projectId: 'a',

  });
  await fireEvent.click(screen.getByRole('combobox'));
  expect(screen.getByRole('option', { name: /edge-sync\s*\/one\/edge-sync/ })).toBeTruthy();
  expect(screen.getByRole('option', { name: /edge-sync\s*\/two\/edge-sync/ })).toBeTruthy();
  const options = screen.getAllByRole('option');
  expect(options.at(-1)?.textContent).toContain('Add project');
});


it('starts a Session from the primary button', async () => {
  const onnew = vi.fn();
  render(ProjectBar, { ...base, onnew, projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }], projectId: 'p' });
  const button = screen.getByRole('button', { name: 'New session' });
  expect(button.className).not.toContain('lg:hidden');
  await fireEvent.click(button);
  expect(onnew).toHaveBeenCalledTimes(1);
});

it('leaves the New session button to the open sidebar on wide screens', () => {
  render(ProjectBar, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sidebarOpen: true
  });
  expect(screen.getByRole('button', { name: 'New session' }).className).toContain('lg:hidden');
});

it('keeps a ghost New session button and an icon-only menu on phones', () => {
  render(ProjectBar, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  expect(screen.getByRole('button', { name: 'New session' }).className).toContain('max-sm:bg-transparent');
  const menu = screen.getByRole('button', { name: 'Settings' });
  expect(menu.textContent?.trim()).toBe('');
  expect(menu.className).toContain('size-9');
});

it('offers the command palette from its menu when the header has no magnifier', async () => {
  const onpalette = vi.fn();
  render(ProjectBar, {
    ...base,
    onpalette,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  await fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  await fireEvent.click(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Commands' }));
  expect(onpalette).toHaveBeenCalledTimes(1);
});


it('forwards disabled reasons to the Editor and Issues rows', async () => {
  render(ProjectBar, {
    ...base,
    editorDisabledReason: 'No session yet',
    issuesDisabledReason: 'No session yet',
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  await fireEvent.click(screen.getByLabelText('Settings'));
  const nav = screen.getByRole('navigation', { name: 'Menu' });
  expect(within(nav).getAllByText('No session yet')).toHaveLength(2);
});
