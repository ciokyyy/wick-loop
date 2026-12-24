import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import Prompts from './Prompts.svelte';

afterEach(() => vi.restoreAllMocks());

const info = {
  id: 'tool.edit.description',
  defaultHash: 'a',
  overrideHash: null,
  activeHash: 'a',
  differs: false,
  error: null
};

it('opens a prompt and shows its active text', async () => {
  vi.spyOn(api, 'listPrompts').mockResolvedValue([info]);
  vi.spyOn(api, 'getPrompt').mockResolvedValue({ id: info.id, text: 'Active edit text' });
  render(Prompts);

  await fireEvent.click(await screen.findByRole('button', { name: /tool\.edit\.description/ }));
  expect(screen.queryByRole('region', { name: 'Prompt templates' })).toBeNull();
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('Active edit text');
});

it('shows a matched skeleton while prompt templates load', async () => {
  let resolvePrompts!: (prompts: typeof info[]) => void;
  vi.spyOn(api, 'listPrompts').mockReturnValue(new Promise((resolve) => { resolvePrompts = resolve; }));
  render(Prompts);
  expect(screen.getByRole('status', { name: 'Loading prompts' })).toBeTruthy();
  expect(screen.queryByText('No prompts available')).toBeNull();
  expect(screen.queryByText('0')).toBeNull();
  resolvePrompts([info]);
  expect(await screen.findByRole('button', { name: /tool\.edit\.description/ })).toBeTruthy();
  expect(screen.queryByRole('status', { name: 'Loading prompts' })).toBeNull();
});

it('explains an empty prompt list with an action instead of a bare sentence', async () => {
  const listPrompts = vi.spyOn(api, 'listPrompts').mockResolvedValue([]);
  render(Prompts);
  const empty = await screen.findByText('No prompts available');
  expect(empty.closest('[data-empty-state]')?.querySelector('svg')).toBeTruthy();
  expect(screen.getByText('The daemon has not registered any editable prompt templates.')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Reload prompts' }));
  await waitFor(() => expect(listPrompts).toHaveBeenCalledTimes(2));
});

it('shows matched list and editor skeletons then the unselected editor empty state', async () => {
  let resolvePrompts!: (prompts: typeof info[]) => void;
  vi.spyOn(api, 'listPrompts').mockReturnValue(new Promise<typeof info[]>((resolve) => { resolvePrompts = resolve; }));
  const view = render(Prompts);
  expect(screen.getByRole('status', { name: 'Loading prompts' })).toBeTruthy();
  expect(screen.getByRole('status', { name: 'Loading editor panel' })).toBeTruthy();
  resolvePrompts([info]);
  expect(await screen.findByRole('button', { name: /tool\.edit\.description/ })).toBeTruthy();
  expect(screen.queryByRole('status', { name: 'Loading editor panel' })).toBeNull();
  const empty = screen.getByText('Choose a prompt to edit it.').closest('[data-empty-state]');
  expect(empty?.querySelector('svg')).toBeTruthy();
  expect(view.container.querySelector('.fade-in')).toBeTruthy();
});

it('hides false empty states when loading prompts fails', async () => {
  vi.spyOn(api, 'listPrompts').mockRejectedValue(new Error('prompts unavailable'));
  render(Prompts);
  expect(await screen.findByRole('alert')).toBeTruthy();
  expect(screen.queryByText('No prompts available')).toBeNull();
  expect(screen.queryByText('Choose a prompt to edit it.')).toBeNull();
});
