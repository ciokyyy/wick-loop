import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import Sidebar from './Sidebar.svelte';

const projects = [{ id: 'p1', name: 'wick-loop', root: '/root/projects/wick-loop', tools: [] }];
const sessions = [
  { id: 's1', projectId: 'p1', title: 'Fix the feed', model: 'claude/sonnet', updatedAt: Date.now() - 120_000 }
];

function props(extra = {}) {
  return {
    projects,
    projectId: 'p1',
    models: [],
    sessions,
    statuses: { s1: 'idle' },
    onselect: vi.fn(),
    onrename: vi.fn(),
    ondelete: vi.fn(),
    onselectproject: vi.fn(),
    onnew: vi.fn(),
    onnewproject: vi.fn(),
    onprojectsettings: vi.fn(),
    onsettings: vi.fn(),
    onstatus: vi.fn(),
    onproviders: vi.fn(),
    onusage: vi.fn(),
    oncollapse: vi.fn(),
    ...extra
  } as never;
}

it('lists the Sessions and starts a new one', async () => {
  const onnew = vi.fn();
  const onselect = vi.fn();
  render(Sidebar, props({ onnew, onselect }));
  await fireEvent.click(screen.getByRole('button', { name: 'New session' }));
  expect(onnew).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByText('Fix the feed'));
  expect(onselect).toHaveBeenCalledWith('s1');
});

it('navigates from the footer and marks the current page', async () => {
  const onprojectsettings = vi.fn();
  const onusage = vi.fn();
  const onproviders = vi.fn();
  const onstatus = vi.fn();
  const onsettings = vi.fn();
  render(
    Sidebar,
    props({ onprojectsettings, onusage, onproviders, onstatus, onsettings, active: 'usage' })
  );
  expect(screen.getByRole('button', { name: 'Usage' }).getAttribute('aria-current')).toBe('page');
  expect(screen.getByRole('button', { name: 'Settings' }).getAttribute('aria-current')).toBeNull();
  for (const [name, call] of [
    ['Project settings', onprojectsettings],
    ['Usage', onusage],
    ['Providers', onproviders],
    ['Status', onstatus],
    ['Settings', onsettings]
  ] as const) {
    await fireEvent.click(screen.getByRole('button', { name }));
    expect(call).toHaveBeenCalledTimes(1);
  }
});

it('folds away from its header button', async () => {
  const oncollapse = vi.fn();
  render(Sidebar, props({ oncollapse }));
  await fireEvent.click(screen.getByRole('button', { name: 'Hide sidebar' }));
  expect(oncollapse).toHaveBeenCalledTimes(1);
});

it('offers one search field that opens the command palette, and a compact new-session button', async () => {
  const onsearch = vi.fn();
  const onnew = vi.fn();
  render(Sidebar, props({ onsearch, onnew }));
  expect(screen.getAllByLabelText('Search sessions')).toHaveLength(1);
  expect(screen.queryByRole('button', { name: 'Search Sessions and commands' })).toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: 'Command palette' }));
  expect(onsearch).toHaveBeenCalledTimes(1);
  await fireEvent.click(screen.getByRole('button', { name: 'New session' }));
  expect(onnew).toHaveBeenCalledTimes(1);
});

it('keeps the global navigation in one compact dock', () => {
  render(Sidebar, props({ active: 'status' }));
  const dock = screen.getByRole('navigation', { name: 'Global navigation' });
  expect(dock.className).toContain('h-11');
  expect(screen.getByRole('button', { name: 'Status' }).getAttribute('aria-current')).toBe('page');
});
