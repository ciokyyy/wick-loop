import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import SessionFilesPanel from './SessionFilesPanel.svelte';

const files = (over: Record<string, unknown> = {}) => ({
  source: 'session',
  isGitRepo: true,
  files: [
    { path: 'src/app.ts', status: 'M', added: 12, removed: 3, diff: '@@ -1 +1 @@\n-old\n+new', truncated: false },
    { path: 'src/new.ts', status: 'A', added: 20, removed: 0, diff: '+hello', truncated: true }
  ],
  ...over
});

afterEach(() => vi.restoreAllMocks());

it('lists session files with badges and expands a diff', async () => {
  const spy = vi.spyOn(api, 'sessionFiles').mockResolvedValue(files() as never);
  render(SessionFilesPanel, { sessionId: 's1' });
  await waitFor(() => expect(screen.getByText('src/app.ts')).toBeTruthy());
  expect(spy).toHaveBeenCalledWith('s1', 'session');
  expect(screen.getByText('+12')).toBeTruthy();
  expect(screen.getByText('-3')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: /src\/app\.ts/ }));
  expect(screen.getByText('+new')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: /src\/new\.ts/ }));
  expect(screen.getByText('Diff truncated for this view.')).toBeTruthy();
});

it('switches to working tree and handles non-git repos', async () => {
  const spy = vi.spyOn(api, 'sessionFiles').mockImplementation(async (_id, source) =>
    (source === 'working_tree' ? files({ source: 'working_tree', isGitRepo: false, files: [] }) : files()) as never
  );
  render(SessionFilesPanel, { sessionId: 's1' });
  await waitFor(() => expect(screen.getByText('src/app.ts')).toBeTruthy());
  await fireEvent.click(screen.getByRole('button', { name: 'Working tree' }));
  await waitFor(() => expect(screen.getByText('Not a git repository')).toBeTruthy());
  expect(spy).toHaveBeenLastCalledWith('s1', 'working_tree');
});

it('shows an honest empty state for a session with no edits', async () => {
  vi.spyOn(api, 'sessionFiles').mockResolvedValue(files({ files: [] }) as never);
  render(SessionFilesPanel, { sessionId: 's1' });
  await waitFor(() => expect(screen.getByText('No files edited in this session yet')).toBeTruthy());
});
