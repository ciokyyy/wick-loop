import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import DraftSession from './DraftSession.svelte';

vi.mock('$lib/api', () => ({ api: { listSkills: vi.fn(async () => [{ name: 'ui-polish', description: 'Polish the UI', origin: 'human', path: '/root/wick/.agents/skills/ui-polish/SKILL.md', project: true }]) } }));

const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.skills', true)];
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.clearAllMocks();
  localStorage.clear();
});

it('keeps the greeting central and sends the selected model effort from the bottom controls', async () => {
  const onsubmit = vi.fn();
  render(DraftSession, { sessionId: 'draft:test', model: 'claude/opus', models: [
    { id: 'claude/opus', label: 'Opus', provider: 'claude', source: 'claude', kind: 'chat', efforts: ['low', 'max'], image_input: true, context_window: 1000000, stale: false, updated_at: 0 }
  ], onsubmit });
  expect(screen.getByRole('heading', { name: 'What are we building tonight?' })).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Choose model and reasoning effort' }));
  await fireEvent.click(await screen.findByRole('button', { name: 'max' }));
  await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'hello' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  expect(onsubmit).toHaveBeenCalledWith('hello', [], 'max');
});
it('shows the Project chip and turns a Project skill into a starter prompt', async () => {
  render(DraftSession, { sessionId: 'draft:p', model: 'claude/opus', project: { id: 'p', name: 'Wick', root: '/root/wick' }, models: [
    { id: 'claude/opus', label: 'Opus', provider: 'claude', source: 'claude', kind: 'chat', efforts: ['low', 'max'], image_input: true, context_window: 1000000, stale: false, updated_at: 0 }
  ], onsubmit: vi.fn() });
  expect(screen.getByText('Wick')).toBeTruthy();
  expect(screen.getByText('/root/wick')).toBeTruthy();
  await fireEvent.click(await screen.findByRole('button', { name: 'ui-polish' }));
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('/ui-polish ');
});

it('skips skill starters when plugin.skills is disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.skills', false)];
  render(DraftSession, {
    sessionId: 'draft:p',
    model: 'claude/opus',
    project: { id: 'p', name: 'Wick', root: '/root/wick' },
    models: [
      { id: 'claude/opus', label: 'Opus', provider: 'claude', source: 'claude', kind: 'chat', efforts: ['low', 'max'], image_input: true, context_window: 1000000, stale: false, updated_at: 0 }
    ],
    onsubmit: vi.fn()
  });
  await Promise.resolve();
  expect(api.listSkills).not.toHaveBeenCalled();
  expect(screen.queryByRole('button', { name: 'ui-polish' })).toBeNull();
});

it('waits for plugins before fetching skill starters', async () => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  render(DraftSession, {
    sessionId: 'draft:p',
    model: 'claude/opus',
    project: { id: 'p', name: 'Wick', root: '/root/wick' },
    models: [
      { id: 'claude/opus', label: 'Opus', provider: 'claude', source: 'claude', kind: 'chat', efforts: ['low', 'max'], image_input: true, context_window: 1000000, stale: false, updated_at: 0 }
    ],
    onsubmit: vi.fn()
  });
  await Promise.resolve();
  expect(api.listSkills).not.toHaveBeenCalled();
  pluginStore.plugins = [pluginEntry('plugin.skills', true)];
  pluginStore.loaded = true;
  await vi.waitFor(() => expect(api.listSkills).toHaveBeenCalledWith('p'));
  expect(await screen.findByRole('button', { name: 'ui-polish' })).toBeTruthy();
});

it('forwards the voice flag from the composer', async () => {
  localStorage.setItem('wick-loop:draft-voice:draft:test', '1');
  const onsubmit = vi.fn();
  render(DraftSession, { sessionId: 'draft:test', model: 'claude/opus', models: [
    { id: 'claude/opus', label: 'Opus', provider: 'claude', source: 'claude', kind: 'chat', efforts: [], image_input: true, context_window: 1000000, stale: false, updated_at: 0 }
  ], onsubmit });
  await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'spoken' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  expect(onsubmit).toHaveBeenCalledWith('spoken', [], '', true);
});
