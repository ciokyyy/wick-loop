import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { pluginStore } from '$lib/plugins/store.svelte';
import SessionMenu from './SessionMenu.svelte';

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

const project = { id: 'p1', name: 'wick-loop', root: '/project' } as never;
const session = { id: 's1', projectId: 'p1', title: 'Cache work' } as never;
const link = `${window.location.origin}/p/p1/s/s1`;

function clipboard() {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  return writeText;
}

it('opens the menu after a long press and copies the link or the reference block', async () => {
  const writeText = clipboard();
  const { container } = render(SessionMenu, { session, project });

  await fireEvent.pointerDown(container.querySelector('div.min-w-0')!, { button: 0, clientX: 0, clientY: 0 });
  await new Promise((resolve) => setTimeout(resolve, 520));

  await fireEvent.click(screen.getByText('Copy link'));
  expect(writeText).toHaveBeenCalledWith(link);
  expect(screen.queryByText('Copy link')).toBeNull();

  await fireEvent.contextMenu(container.querySelector('div.min-w-0')!);
  await fireEvent.click(screen.getByText('Copy session reference'));
  expect(writeText).toHaveBeenLastCalledWith(
    `Session: Cache work\nProject: wick-loop (/project)\nURL: ${link}`
  );
  expect(screen.queryByText('Copy link')).toBeNull();
});

it('opens the menu on a right click without a hold', async () => {
  clipboard();
  const { container } = render(SessionMenu, { session, project });
  await fireEvent.contextMenu(container.querySelector('div.min-w-0')!);
  expect(screen.getByText('Copy link')).toBeTruthy();
});

it('builds the share link on the configured base URL', async () => {
  const writeText = clipboard();
  const { container } = render(SessionMenu, { session, project, baseUrl: 'https://box.ts.net' });

  await fireEvent.contextMenu(container.querySelector('div.min-w-0')!);
  await fireEvent.click(screen.getByText('Copy link'));

  expect(writeText).toHaveBeenCalledWith('https://box.ts.net/p/p1/s/s1');
});
it('leads each row with an icon and links the spec', async () => {
  clipboard();
  const { container } = render(SessionMenu, { session, project });
  await fireEvent.contextMenu(container.querySelector('div.min-w-0')!);

  const rows = screen.getAllByRole('menuitem');
  expect(rows).toHaveLength(3);
  for (const r of rows) expect(r.querySelector('svg')).toBeTruthy();
  expect(rows[2].getAttribute('href')).toMatch(/\/p\/p1\/s\/s1\/spec$/);
});

it('hides the spec link when plugin.spec is disabled', async () => {
  clipboard();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.spec', kind: 'builtin', enabled: false, devMode: false, active: false,
    state: 'disabled', generation: 0, error: null, manifest: null
  }];
  const { container } = render(SessionMenu, { session, project });
  await fireEvent.contextMenu(container.querySelector('div.min-w-0')!);
  expect(screen.getAllByRole('menuitem')).toHaveLength(2);
  expect(screen.queryByRole('menuitem', { name: 'Spec' })).toBeNull();
});
