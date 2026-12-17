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

it('opens the Settings popover with the Project and Global groups', async () => {
  const onproject = vi.fn();
  const onsettings = vi.fn();
  const onproviders = vi.fn();
  const onusage = vi.fn();
  const onstatus = vi.fn();
  render(ProjectBar, {
    ...base,
    onproject,
    onsettings,
    onproviders,
    onusage,
    onstatus,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p'
  });
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  const open = () => fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  await open();
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getAllByRole('button').map((item) => item.textContent?.replace('›', '').trim())).toEqual([
    'Project settings',
    'Settings',
    'Providers',
    'Usage',
    'Status'
  ]);
  expect(screen.getByText('Project · P')).toBeTruthy();
  expect(screen.getByText('Global')).toBeTruthy();
  await fireEvent.keyDown(window, { key: 'Escape' });
  expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  for (const [name, call] of [
    ['Project settings', onproject],
    ['Settings', onsettings],
    ['Providers', onproviders],
    ['Usage', onusage],
    ['Status', onstatus]
  ] as const) {
    if (!screen.queryByRole('navigation', { name: 'Menu' })) await open();
    await fireEvent.click(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name }));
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
  await fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Project settings' }).className).toContain('bg-surface-1');
  expect(within(screen.getByRole('navigation', { name: 'Menu' })).getByRole('button', { name: 'Settings' }).className).not.toContain('bg-surface-1');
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
