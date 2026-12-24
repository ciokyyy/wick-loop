import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import { registerSlotItem } from '$lib/plugins/slots.svelte';
import CommandPalette from './CommandPalette.svelte';

const session = (id: string, title: string, model = 'claude/sonnet') => ({
  id,
  project_id: 'p',
  title,
  model,
  created_at: '2026-12-13T10:00:00Z',
  updated_at: '2026-12-13T10:00:00Z',
  tokens_in: 0,
  tokens_out: 0,
  cost_usd: 0
});

const setup = (over: Record<string, unknown> = {}) => {
  const onclose = vi.fn();
  const onsession = vi.fn();
  const onnew = vi.fn();
  render(CommandPalette, {
    open: true,
    onclose,
    onsession,
    sessions: [session('s1', 'Fix the composer'), session('s2', 'Audit the sidebar', 'openai/gpt-5')],
    commands: [
      { id: 'new', label: 'New session', group: 'Actions', run: onnew },
      { id: 'usage', label: 'Usage', group: 'Views', run: vi.fn() }
    ],
    ...over
  } as never);
  return { onclose, onsession, onnew };
};

it('lists Sessions and commands, and filters them as you type', async () => {
  setup();
  expect(screen.getByRole('option', { name: /Fix the composer/ })).toBeTruthy();
  expect(screen.getByRole('option', { name: /New session/ })).toBeTruthy();
  await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'gpt' } });
  expect(screen.getByRole('option', { name: /Audit the sidebar/ })).toBeTruthy();
  expect(screen.queryByRole('option', { name: /Fix the composer/ })).toBeNull();
  await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'nothing' } });
  expect(screen.getByText('No matches')).toBeTruthy();
});

it('runs the highlighted Session on Enter and closes', async () => {
  const { onsession, onclose } = setup();
  await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'audit' } });
  await fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
  expect(onsession).toHaveBeenCalledTimes(1);
  expect(onsession.mock.calls[0][0].id).toBe('s2');
  expect(onclose).toHaveBeenCalled();
});

it('moves the highlight with the arrow keys', async () => {
  setup();
  const combobox = screen.getByRole('combobox');
  const options = () => screen.getAllByRole('option');
  expect(options()[0].getAttribute('aria-selected')).toBe('true');
  await fireEvent.keyDown(combobox, { key: 'ArrowDown' });
  expect(options()[1].getAttribute('aria-selected')).toBe('true');
  await fireEvent.keyDown(combobox, { key: 'ArrowUp' });
  expect(options()[0].getAttribute('aria-selected')).toBe('true');
});

it('closes on Escape', async () => {
  const { onclose } = setup();
  await fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Escape' });
  expect(onclose).toHaveBeenCalledTimes(1);
});

it('runs the first command after filtering by its name', async () => {
  const { onnew, onclose } = setup();
  await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'new' } });
  await fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
  expect(onnew).toHaveBeenCalledTimes(1);
  expect(onclose).toHaveBeenCalled();
});

it('merges slot-contributed commands and runs them on Enter', async () => {
  const run = vi.fn();
  const dispose = registerSlotItem('commandPalette.commands', {
    id: 'demo.lint', pluginId: 'core', order: 15, label: 'Lint workspace', group: 'Plugins', hint: 'demo', icon: 'code', run
  });
  try {
    const { onclose } = setup();
    expect(screen.getByRole('option', { name: /Lint workspace/ })).toBeTruthy();
    await fireEvent.input(screen.getByRole('combobox'), { target: { value: 'lint' } });
    expect(screen.queryByRole('option', { name: /New session/ })).toBeNull();
    await fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    expect(run).toHaveBeenCalledTimes(1);
    expect(onclose).toHaveBeenCalled();
  } finally {
    dispose();
  }
});

it('merges commands with repeated group names into one section', () => {
  setup({
    commands: [
      { id: 'a', label: 'Alpha', group: 'Views', run: vi.fn() },
      { id: 'b', label: 'Beta', group: 'Projects', run: vi.fn() },
      { id: 'c', label: 'Gamma', group: 'Views', run: vi.fn() }
    ]
  });
  expect(screen.getByRole('option', { name: /Alpha/ })).toBeTruthy();
  expect(screen.getByRole('option', { name: /Gamma/ })).toBeTruthy();
  expect(screen.getAllByText('Views')).toHaveLength(1);
});
