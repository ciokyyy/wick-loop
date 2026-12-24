import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import CommandPalette from './CommandPalette.svelte';
import { pluginStore } from '$lib/plugins/store.svelte';
import Composer from './Composer.svelte';
import { insertIntoComposer, takeComposerInsert } from '$lib/composerInsert.svelte';
import {
  addComposerContext,
  clearComposerContext,
  composerContextChips,
  formatPluginContextPrefix
} from '$lib/plugins/slots.svelte';

function setup(extra = {}) {
  vi.stubGlobal('URL', { createObjectURL: vi.fn(() => 'blob:preview'), revokeObjectURL: vi.fn() });
  return render(Composer, { onsubmit: vi.fn(), oncancel: vi.fn(), ...extra });
}
const image = () => new File(['pixels'], 'screen.png', { type: 'image/png' });
const doc = () => new File(['pages'], 'notes.pdf', { type: 'application/pdf' });
const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.skills', true), pluginEntry('plugin.transcribe', true)];
});
const originalScrollIntoView = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
afterEach(() => {
  if (originalScrollIntoView) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', originalScrollIntoView);
  else delete (HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});
describe('Composer attachments', () => {
  it('sends an image-only prompt and clears its preview after success', async () => {
    const onsubmit = vi.fn();
    const view = setup({ onsubmit });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [image()] } });
    expect(screen.getByAltText('screen.png')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('', [expect.any(File)]));
    await waitFor(() => expect(screen.queryByAltText('screen.png')).toBeNull());
  });

  it('clears text and attachments immediately while send is still in flight', async () => {
    let release!: () => void;
    const onsubmit = vi.fn(() => new Promise<void>((resolve) => { release = resolve; }));
    const view = setup({ onsubmit });
    const box = screen.getByRole('textbox') as HTMLTextAreaElement;
    await fireEvent.input(box, { target: { value: 'queued text' } });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [image()] } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(box.value).toBe('');
    expect(screen.queryByAltText('screen.png')).toBeNull();
    release();
    await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('queued text', [expect.any(File)]));
  });

  it('keeps images and draft on failure', async () => {
    const view = setup({ onsubmit: vi.fn().mockRejectedValue(new Error('Upload failed')) });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [image()] } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByText('Upload failed')).toBeTruthy();
    expect(screen.getByAltText('screen.png')).toBeTruthy();
  });

  it('sends images with a steer while a session is working', async () => {
    const onsubmit = vi.fn();
    const view = setup({ onsubmit });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [image()] } });
    await view.rerender({ working: true });
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'look at this' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Steer' }));
    await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('look at this', [expect.any(File)]));
    await waitFor(() => expect(screen.queryByAltText('screen.png')).toBeNull());
  });

  it('rejects image attachments for a text-only model', async () => {
    const view = setup({ imageInput: false });
    await fireEvent.paste(screen.getByRole('textbox'), { clipboardData: { files: [image()] } });
    expect(screen.queryByAltText('screen.png')).toBeNull();
    expect(screen.getByText(/does not support images/i)).toBeTruthy();
  });

  it('attaches another file as a chip and sends it with the prompt', async () => {
    const onsubmit = vi.fn();
    const view = setup({ onsubmit });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [doc()] } });
    expect(screen.getByText('notes.pdf')).toBeTruthy();
    expect(screen.queryByAltText('notes.pdf')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('', [expect.any(File)]));
    await waitFor(() => expect(screen.queryByText('notes.pdf')).toBeNull());
  });

  it('accepts another file on a text-only model and still refuses images', async () => {
    setup({ imageInput: false });
    await fireEvent.paste(screen.getByRole('textbox'), { clipboardData: { files: [image(), doc()] } });
    expect(screen.getByText('notes.pdf')).toBeTruthy();
    expect(screen.queryByAltText('screen.png')).toBeNull();
    expect(screen.getByText(/does not support images/i)).toBeTruthy();
  });

  it('keeps both kinds of attachment on failure', async () => {
    const view = setup({ onsubmit: vi.fn().mockRejectedValue(new Error('Upload failed')) });
    await fireEvent.change(view.container.querySelector('input[type=file]')!, { target: { files: [image(), doc()] } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByText('Upload failed')).toBeTruthy();
    expect(screen.getByAltText('screen.png')).toBeTruthy();
    expect(screen.getByText('notes.pdf')).toBeTruthy();
  });
});

it('restores text drafts per session and clears only after successful send', async () => {
  localStorage.clear();
  let view = setup({ sessionId: 'draft-one' });
  await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'unfinished' } });
  view.unmount();
  view = setup({ sessionId: 'draft-two' });
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('');
  view.unmount();
  view = setup({ sessionId: 'draft-one' });
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('unfinished');
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe(''));
  view.unmount();
  setup({ sessionId: 'draft-one' });
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('');
});

it('holds a screen wake lock while recording a voice note', async () => {
  const release = vi.fn().mockResolvedValue(undefined);
  const request = vi.fn().mockResolvedValue({ release });
  vi.stubGlobal('navigator', {
    mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) },
    wakeLock: { request }
  });
  vi.stubGlobal('MediaRecorder', class {
    static isTypeSupported = () => true;
    mimeType = 'audio/webm';
    state = 'inactive';
    onstop: (() => void) | null = null;
    start() { this.state = 'recording'; }
    stop() { this.state = 'inactive'; this.onstop?.(); }
  });
  const view = setup();
  await fireEvent.click(screen.getByRole('button', { name: 'Record voice note' }));
  await waitFor(() => expect(request).toHaveBeenCalledWith('screen'));
  view.unmount();
  await waitFor(() => expect(release).toHaveBeenCalled());
});

it('retries a voice note whose transcription failed', async () => {
  vi.stubGlobal('navigator', {
    mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) }
  });
  vi.stubGlobal('MediaRecorder', class {
    static isTypeSupported = () => true;
    mimeType = 'audio/webm';
    state = 'inactive';
    onstop: (() => void) | null = null;
    start() { this.state = 'recording'; }
    stop() { this.state = 'inactive'; this.onstop?.(); }
  });
  vi.stubGlobal('fetch', vi.fn()
    .mockRejectedValueOnce(new TypeError('Failed to fetch'))
    .mockResolvedValue({ ok: true, headers: { get: () => 'application/json' }, json: async () => ({ text: 'hello there' }) }));
  setup();
  await fireEvent.click(screen.getByRole('button', { name: 'Record voice note' }));
  await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
  expect(await screen.findByText('Transcription failed')).toBeTruthy();
  expect(screen.getByText('Failed to fetch')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  await waitFor(() =>
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('hello there')
  );
  expect(screen.queryByText('Transcription failed')).toBeNull();
});

it('starts the recorder so a second mic tap can stop it', async () => {
  vi.stubGlobal('navigator', {
    mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) }
  });
  vi.stubGlobal('MediaRecorder', class {
    static isTypeSupported = () => true;
    mimeType = 'audio/webm';
    state = 'inactive';
    onstop: (() => void) | null = null;
    start() { this.state = 'recording'; }
    stop() {
      if (this.state !== 'recording') throw new DOMException('Recorder is inactive', 'InvalidStateError');
      this.state = 'inactive';
      this.onstop?.();
    }
  });
  vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
  setup();
  await fireEvent.click(screen.getByRole('button', { name: 'Record voice note' }));
  await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
  expect(await screen.findByText('Transcription failed')).toBeTruthy();
});

it('hides the microphone button while the transcribe plugin is disabled', async () => {
  pluginStore.plugins = [pluginEntry('plugin.skills', true), pluginEntry('plugin.transcribe', false)];
  setup();
  expect(screen.queryByRole('button', { name: 'Record voice note' })).toBeNull();
});

const skills = (names: string[]) => ({
  ok: true,
  headers: { get: () => 'application/json' },
  json: async () => names.map((name) => ({ name, description: `${name} skill`, project: false, origin: 'agent', path: `/skills/${name}` }))
});

describe('Composer slash commands', () => {
  it('opens a skill list on a leading slash and picks one with Enter', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(skills(['ember-flow', 'ember-retro'])));
    setup();
    const box = screen.getByRole('textbox');
    await fireEvent.input(box, { target: { value: '/ember' } });
    expect(await screen.findByRole('option', { name: /ember-flow/ })).toBeTruthy();
    await fireEvent.keyDown(box, { key: 'Enter' });
    expect((box as HTMLTextAreaElement).value).toBe('/ember-flow ');
    await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());
  });

  it('moves the highlight with arrows and picks with Tab', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(skills(['ember-flow', 'ember-retro'])));
    setup();
    const box = screen.getByRole('textbox');
    await fireEvent.input(box, { target: { value: '/ember' } });
    const first = await screen.findByRole('option', { name: /ember-flow/ });
    expect(first.getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(box, { key: 'ArrowDown' });
    const second = screen.getByRole('option', { name: /ember-retro/ });
    expect(second.getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(box, { key: 'ArrowDown' });
    expect(first.getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(box, { key: 'ArrowUp' });
    expect(second.getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(box, { key: 'Tab' });
    expect((box as HTMLTextAreaElement).value).toBe('/ember-retro ');
  });

  it('sends the expanded prompt after picking a skill', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(skills(['ember-flow'])));
    const onsubmit = vi.fn();
    setup({ onsubmit });
    const box = screen.getByRole('textbox');
    await fireEvent.input(box, { target: { value: '/ember' } });
    await screen.findByRole('option', { name: /ember-flow/ });
    await fireEvent.input(box, { target: { value: '/ember-flow build it' } });
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() =>
      expect(onsubmit).toHaveBeenCalledWith('Read `wick://skills/ember-flow` and follow it.\n\nbuild it', [])
    );
  });

  it('expands a steer the same way', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(skills(['ember-flow'])));
    const onsubmit = vi.fn();
    setup({ onsubmit, working: true });
    const box = screen.getByRole('textbox');
    await fireEvent.input(box, { target: { value: '/ember' } });
    await screen.findByRole('option', { name: /ember-flow/ });
    await fireEvent.input(box, { target: { value: '/ember-flow keep going' } });
    await fireEvent.keyDown(box, { key: 'Escape' });
    await fireEvent.click(screen.getByRole('button', { name: 'Steer' }));
    await waitFor(() =>
      expect(onsubmit).toHaveBeenCalledWith('Read `wick://skills/ember-flow` and follow it.\n\nkeep going', [])
    );
  });

  it('sends the draft as typed and says so when the skill list fails', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
    const onsubmit = vi.fn();
    setup({ onsubmit });
    const box = screen.getByRole('textbox');
    await fireEvent.input(box, { target: { value: '/ember-flow build it' } });
    expect(await screen.findByText('skill list unavailable')).toBeTruthy();
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('/ember-flow build it', []));
  });
});

describe('Composer working edge', () => {
  it('runs a hairline beam along the top edge only while a turn is running', async () => {
    const view = setup();
    expect(screen.queryByTestId('composer-beam')).toBeNull();
    await view.rerender({ working: true });
    expect(screen.getByTestId('composer-beam')).toBeTruthy();
    await view.rerender({ working: false });
    expect(screen.queryByTestId('composer-beam')).toBeNull();
  });

  it('keeps the send button shrunk until there is something to send', async () => {
    setup();
    const send = screen.getByRole('button', { name: 'Send' });
    expect(send.className).toContain('disabled:bg-surface-2');
    expect(send.className).toContain('disabled:text-fg-disabled');
    expect(send.className).toContain('disabled:shadow-none');
    expect(send.className).not.toContain('disabled:scale-90');
    expect(send.className).not.toContain('disabled:opacity-40');
    await fireEvent.input(screen.getByLabelText('Message'), { target: { value: 'hello' } });
    expect((send as HTMLButtonElement).disabled).toBe(false);
    expect(send.className).toContain('ui-press');
    expect(send.className).toContain('ui-press');
  });
});
describe('Composer identity', () => {
  it('shows the model name and effort beside its provider, and fills from a starter', async () => {
    setup({
      model: 'Opus', providerIcon: 'claude', effort: 'max',
      starters: [{ label: 'ui-polish', text: '/ui-polish ' }]
    });
    const pill = screen.getByRole('button', { name: 'Choose model and reasoning effort' });
    expect(pill.textContent).toContain('Opus');
    expect(pill.textContent).toContain('max');
    await fireEvent.click(screen.getByRole('button', { name: 'ui-polish' }));
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('/ui-polish ');
  });

  it('applies a model or effort choice immediately from the anchored picker', async () => {
    const onselectmodel = vi.fn();
    const models = [
      { id: 'a', provider: 'claude', label: 'Alpha', kind: 'chat', efforts: ['low'], image_input: true, context_window: 200000, source: 'claude', stale: false, updated_at: 0, cost: { inputPerM: 3, outputPerM: 15, cacheReadPerM: 0.3, cacheWritePerM: 3.75 } },
      { id: 'b', provider: 'agy', label: 'Beta', kind: 'chat', efforts: ['max'], image_input: true, context_window: 1000000, source: 'agy', stale: false, updated_at: 0 }
    ];
    setup({ modelId: 'a', model: 'Alpha', effort: 'low', models, onselectmodel });
    await fireEvent.click(screen.getByRole('button', { name: 'Choose model and reasoning effort' }));
    expect(screen.getByRole('combobox', { name: 'Search models' })).toBeTruthy();
    expect(screen.getByText('$3/$15 per M')).toBeTruthy();
    await fireEvent.click(screen.getByRole('radio', { name: 'low' }));
    expect(onselectmodel).toHaveBeenCalledWith({ model: 'a', thoughtLevel: 'low' });
    await fireEvent.click(screen.getByRole('option', { name: /Beta/ }));
    expect(onselectmodel).toHaveBeenCalledWith({ model: 'b', thoughtLevel: 'max' });
  });
  it('opens the model picker full-screen and marks the current model', async () => {
    const scrollIntoView = vi.fn();
    Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { configurable: true, value: scrollIntoView });
    const models = Array.from({ length: 120 }, (_, i) => ({
      id: `m-${i}`, provider: 'agy', label: `Model ${i}`, kind: 'chat', efforts: ['high'],
      image_input: true, context_window: 200000, source: 'agy', stale: false, updated_at: 0
    }));
    setup({ modelId: 'm-0', model: 'Model 0', effort: 'high', models });
    await fireEvent.click(screen.getByRole('button', { name: 'Choose model and reasoning effort' }));
    const dialog = screen.getByRole('dialog');
    expect(dialog.getAttribute('data-fullscreen')).toBe('true');
    expect(dialog.className).toContain('fixed inset-0');
    expect(dialog.className).not.toContain('sm:rounded-2xl');
    const viewport = screen.getByTestId('composer-model-list');
    expect(viewport.className).not.toContain('max-h-');
    const current = screen.getByRole('option', { name: /^Model 0 ·/ });
    expect(current.getAttribute('data-active')).toBe('true');
    expect(current.querySelector('[data-check="true"]')).toBeTruthy();
    await vi.waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith({ block: 'center' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Close model picker' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('closes the model picker when another overlay opens', async () => {
    setup({
      modelId: 'm-0', model: 'Model 0', effort: 'high',
      models: [{ id: 'm-0', provider: 'agy', label: 'Model 0', kind: 'chat', efforts: ['high'], image_input: true, context_window: 200000, source: 'agy', stale: false, updated_at: 0 }]
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Choose model and reasoning effort' }));
    expect(screen.getByTestId('composer-model-list')).toBeTruthy();
    render(CommandPalette, { props: { open: true, onclose: vi.fn(), onsession: vi.fn() } });
    await vi.waitFor(() => expect(screen.queryByTestId('composer-model-list')).toBeNull());
  });
});

describe('Composer plugin context', () => {
  it('renders context chips and removes one on click', async () => {
    const onRemoveContextChip = vi.fn();
    setup({
      contextChips: [{ pluginId: 'demo-panel', id: 'el-1', label: 'Hero card', content: '<div/>' }],
      onRemoveContextChip
    });
    expect(screen.getByText('Hero card')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Hero card' }));
    expect(onRemoveContextChip).toHaveBeenCalledWith('demo-panel', 'el-1');
  });

  it('prepends plugin context after slash expansion without writing it into the draft', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(skills(['ember-flow'])));
    const chips = [{ pluginId: 'demo-panel', id: 'el-1', label: 'Hero', content: '<section/>' }];
    const onsubmit = vi.fn();
    const onClearContextChips = vi.fn();
    setup({ onsubmit, contextChips: chips, onClearContextChips });
    const box = screen.getByRole('textbox') as HTMLTextAreaElement;
    await fireEvent.input(box, { target: { value: '/ember' } });
    await screen.findByRole('option', { name: /ember-flow/ });
    await fireEvent.input(box, { target: { value: '/ember-flow build it' } });
    await fireEvent.keyDown(box, { key: 'Enter' });
    const expanded = 'Read `wick://skills/ember-flow` and follow it.\n\nbuild it';
    await waitFor(() =>
      expect(onsubmit).toHaveBeenCalledWith(formatPluginContextPrefix(chips) + expanded, [])
    );
    expect(box.value).toBe('');
  });

  it('clears chips optimistically before submit resolves and restores them on failure', async () => {
    const order: string[] = [];
    let reject!: (error: Error) => void;
    const onsubmit = vi.fn(() => {
      order.push('onsubmit');
      return new Promise<void>((_, fail) => { reject = fail; });
    });
    const onClearContextChips = vi.fn(() => order.push('clear'));
    const onRestoreContextChips = vi.fn();
    const chips = [{ pluginId: 'demo-panel', id: 'el-1', label: 'Hero', content: '<section/>' }];
    setup({ onsubmit, contextChips: chips, onClearContextChips, onRestoreContextChips });
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'hello' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(onClearContextChips).toHaveBeenCalledTimes(1);
    expect(order).toEqual(['clear', 'onsubmit']);
    expect(onRestoreContextChips).not.toHaveBeenCalled();
    reject(new Error('send failed'));
    expect(await screen.findByText('send failed')).toBeTruthy();
    await waitFor(() => expect(onRestoreContextChips).toHaveBeenCalledWith(chips));
  });

  it('enforces five chips, dedupes ids and truncates oversized content to 8 KiB', () => {
    clearComposerContext();
    addComposerContext('demo-panel', { id: 'c1', label: 'First', content: 'one' });
    addComposerContext('demo-panel', { id: 'c1', label: 'First again', content: 'two' });
    expect(composerContextChips()).toEqual([
      { pluginId: 'demo-panel', id: 'c1', label: 'First again', content: 'two' }
    ]);
    for (let i = 2; i <= 6; i += 1) {
      addComposerContext('demo-panel', { id: `c${i}`, label: `Chip ${i}`, content: `body ${i}` });
    }
    const capped = composerContextChips();
    expect(capped).toHaveLength(5);
    expect(capped.map((chip) => chip.id)).toEqual(['c2', 'c3', 'c4', 'c5', 'c6']);
    clearComposerContext();
    addComposerContext('demo-panel', { id: 'big', label: 'Big', content: 'x'.repeat(9000) });
    const oversized = composerContextChips();
    expect(oversized).toHaveLength(1);
    expect(oversized[0].truncated).toBe(true);
    expect(new TextEncoder().encode(oversized[0].content).length).toBeLessThanOrEqual(8192);
    setup({ contextChips: oversized });
    expect(screen.getByText(/truncated/i)).toBeTruthy();
    clearComposerContext();
  });

  it('drops oldest chips until combined context fits 8 KiB', () => {
    clearComposerContext();
    for (const id of ['a', 'b', 'c', 'd', 'e']) {
      addComposerContext('demo-panel', { id, label: id, content: id.repeat(1000) });
    }
    addComposerContext('demo-panel', { id: 'f', label: 'f', content: 'z'.repeat(7000) });
    const kept = composerContextChips();
    expect(kept.map((chip) => chip.id)).toEqual(['e', 'f']);
    const total = kept.reduce((sum, chip) => sum + new TextEncoder().encode(chip.content).length, 0);
    expect(total).toBeLessThanOrEqual(8192);
    clearComposerContext();
  });

  it('renders composer action buttons in the toolbar', async () => {
    const run = vi.fn();
    setup({
      composerActions: [
        { id: 'act', pluginId: 'demo-panel', order: 1, label: 'Insert snippet', icon: 'sparkles', run }
      ]
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Insert snippet' }));
    expect(run).toHaveBeenCalledTimes(1);
  });
});

it('skips the skill list fetch when plugin.skills is disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.skills', kind: 'builtin', enabled: false, devMode: false, active: false,
    state: 'disabled', generation: 0, error: null, manifest: null
  }];
  const fetchMock = vi.fn().mockResolvedValue(skills(['ember-flow']));
  vi.stubGlobal('fetch', fetchMock);
  setup();
  const box = screen.getByRole('textbox');
  await fireEvent.input(box, { target: { value: '/ember' } });
  await new Promise((resolve) => setTimeout(resolve, 200));
  expect(fetchMock).not.toHaveBeenCalled();
  expect(screen.queryByRole('listbox')).toBeNull();
});

it('waits for plugins before fetching the skill list', async () => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  const fetchMock = vi.fn().mockResolvedValue(skills(['ember-flow']));
  vi.stubGlobal('fetch', fetchMock);
  setup();
  const box = screen.getByRole('textbox');
  await fireEvent.input(box, { target: { value: '/ember' } });
  await new Promise((resolve) => setTimeout(resolve, 200));
  expect(fetchMock).not.toHaveBeenCalled();
  expect(screen.queryByRole('listbox')).toBeNull();
  expect(screen.queryByText('skill list unavailable')).toBeNull();
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

it('inserts pending text at the caret, focuses and never submits', async () => {
  localStorage.clear();
  const onsubmit = vi.fn();
  setup({ sessionId: 'insert-one', onsubmit });
  const box = screen.getByRole('textbox') as HTMLTextAreaElement;
  await fireEvent.input(box, { target: { value: 'hello world' } });
  box.setSelectionRange(5, 5);
  insertIntoComposer('insert-one', 'FIX');
  await waitFor(() => expect(box.value).toBe('hello FIX world'));
  expect(document.activeElement).toBe(box);
  expect(onsubmit).not.toHaveBeenCalled();
  takeComposerInsert('insert-one');
});

it('persists the voice flag in a sibling key and clears it after a successful send', async () => {
  localStorage.clear();
  vi.stubGlobal('navigator', {
    mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) }
  });
  vi.stubGlobal('MediaRecorder', class {
    static isTypeSupported = () => true;
    mimeType = 'audio/webm';
    state = 'inactive';
    onstop: (() => void) | null = null;
    start() { this.state = 'recording'; }
    stop() { this.state = 'inactive'; this.onstop?.(); }
  });
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue({
    ok: true,
    headers: { get: () => 'application/json' },
    json: async () => ({ text: 'dictated words' })
  }));
  const onsubmit = vi.fn();
  let view = setup({ sessionId: 'voice-one', onsubmit });
  await fireEvent.click(screen.getByRole('button', { name: 'Record voice note' }));
  await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
  await waitFor(() => expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('dictated words'));
  expect(localStorage.getItem('wick-loop:draft-voice:voice-one')).toBe('1');
  view.unmount();
  view = setup({ sessionId: 'voice-one', onsubmit });
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('dictated words');
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('dictated words', [], true));
  await waitFor(() => expect(localStorage.getItem('wick-loop:draft-voice:voice-one')).toBeNull());
});

it('keeps a JSON draft and its voice flag in separate localStorage keys', async () => {
  localStorage.clear();
  localStorage.setItem('wick-loop:draft:json-one', '{"json":true}');
  localStorage.setItem('wick-loop:draft-voice:json-one', '1');
  const onsubmit = vi.fn();
  setup({ sessionId: 'json-one', onsubmit });
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('{"json":true}');
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('{"json":true}', [], true));
});

it('restores the draft and voice flag when sending fails', async () => {
  localStorage.clear();
  localStorage.setItem('wick-loop:draft:err-one', 'spoken draft');
  localStorage.setItem('wick-loop:draft-voice:err-one', '1');
  const onsubmit = vi.fn().mockRejectedValue(new Error('Network down'));
  setup({ sessionId: 'err-one', onsubmit });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(screen.getByText('Network down')).toBeTruthy());
  expect(onsubmit).toHaveBeenCalledWith('spoken draft', [], true);
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('spoken draft');
  expect(localStorage.getItem('wick-loop:draft-voice:err-one')).toBe('1');
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(2));
});

it('clears the voice flag when the dictated draft is cleared by hand', async () => {
  localStorage.clear();
  localStorage.setItem('wick-loop:draft:clear-one', 'dictated');
  localStorage.setItem('wick-loop:draft-voice:clear-one', '1');
  const onsubmit = vi.fn();
  setup({ sessionId: 'clear-one', onsubmit });
  const box = screen.getByRole('textbox') as HTMLTextAreaElement;
  await fireEvent.input(box, { target: { value: '' } });
  await waitFor(() => expect(localStorage.getItem('wick-loop:draft-voice:clear-one')).toBeNull());
  await fireEvent.input(box, { target: { value: 'typed' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
  await waitFor(() => expect(onsubmit).toHaveBeenCalledWith('typed', []));
});
