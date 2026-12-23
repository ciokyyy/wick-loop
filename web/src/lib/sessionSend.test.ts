import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { Session } from '$lib/api/types';
import { sessionRuntime } from '$lib/sessionRuntime.svelte';
import { cancel, sendDraft, sendPrompt, takePendingDraftPrompt } from '$lib/sessionSend.svelte';
import { isSteering, withOptimistic, withoutOptimistic } from '$lib/sessionSend';

const makeSession = (id: string): Session => ({
  id,
  projectId: 'p1',
  title: `Session ${id}`,
  model: 'm1',
  thoughtLevel: '',
  parentId: null,
  createdAt: 1,
  updatedAt: 1
});

const deferred = () => {
  let resolve!: () => void;
  let reject!: (cause: Error) => void;
  const promise = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
};

beforeEach(() => {
  sessionRuntime.reset();
  sessionRuntime.selected = 's1';
});

afterEach(() => {
  sessionRuntime.reset();
  vi.restoreAllMocks();
});

it('isSteering is true while working or while sends are in flight', () => {
  expect(isSteering(false, 0)).toBe(false);
  expect(isSteering(true, 0)).toBe(true);
  expect(isSteering(false, 1)).toBe(true);
});

it('optimistic helpers append a user or steer item and remove it by id', () => {
  const base = { items: [], status: 'idle' as const, usage: null };
  const user = withOptimistic(base, 'opt-1', 'hi', 2, false);
  expect(user.status).toBe('working');
  expect(user.items).toEqual([{ id: 'opt-1', kind: 'user', text: 'hi', imagesCount: 2, optimistic: true }]);
  const steer = withOptimistic(user, 'opt-2', 'more', undefined, true);
  expect(steer.status).toBe('working');
  expect(steer.items[1]).toEqual({ id: 'opt-2', kind: 'steer', text: 'more', imagesCount: undefined, route: 'pending', optimistic: true });
  expect(withoutOptimistic(steer, 'opt-1', 'idle').items.map((item) => item.id)).toEqual(['opt-2']);
});

it('sendPrompt on an idle session sends a prompt and marks the session working', async () => {
  const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
  const steer = vi.spyOn(api, 'steer').mockResolvedValue(undefined as never);
  await sendPrompt('hello', []);
  expect(prompt).toHaveBeenCalledWith('s1', 'hello', [], []);
  expect(steer).not.toHaveBeenCalled();
  expect(sessionRuntime.feed.status).toBe('working');
  expect(sessionRuntime.statuses.s1).toBe('working');
  expect(sessionRuntime.feed.items.map((item) => item.kind)).toEqual(['user']);
  expect(sessionRuntime.inFlightSends).toBe(0);
});

it('sendPrompt rejects without a selected session', async () => {
  sessionRuntime.selected = null;
  await expect(sendPrompt('x', [])).rejects.toThrow('Select a Session first.');
});

it('sendPrompt steers while working or while another send is in flight, in order', async () => {
  const gate = deferred();
  const order: string[] = [];
  vi.spyOn(api, 'prompt').mockImplementation(async (_id, text) => {
    order.push(`prompt:${text}`);
    await gate.promise;
  });
  vi.spyOn(api, 'steer').mockImplementation(async (_id, text) => {
    order.push(`steer:${text}`);
  });
  const first = sendPrompt('one', []);
  const second = sendPrompt('two', []);
  expect(sessionRuntime.inFlightSends).toBe(2);
  expect(sessionRuntime.feed.items.map((item) => item.kind)).toEqual(['user', 'steer']);
  gate.resolve();
  await Promise.all([first, second]);
  expect(order).toEqual(['prompt:one', 'steer:two']);
  expect(sessionRuntime.inFlightSends).toBe(0);

  const steer = vi.spyOn(api, 'steer').mockResolvedValue(undefined as never);
  await sendPrompt('three', []);
  expect(steer).toHaveBeenCalledWith('s1', 'three', [], []);
});

it('sendPrompt forwards the voice flag for prompts, async prompts and steers', async () => {
  const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
  const steer = vi.spyOn(api, 'steer').mockResolvedValue(undefined as never);
  await sendPrompt('spoken', [], { voice: true });
  expect(prompt).toHaveBeenCalledWith('s1', 'spoken', [], [], { voice: true });
  expect(sessionRuntime.feed.items[0].voice).toBe(true);
  sessionRuntime.feed = { items: [], status: 'idle', usage: null };
  await sendPrompt('async spoken', [], { async: true, voice: true });
  expect(prompt).toHaveBeenLastCalledWith('s1', 'async spoken', [], [], { async: true, voice: true });
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  await sendPrompt('spoken steer', [], { voice: true });
  expect(steer).toHaveBeenCalledWith('s1', 'spoken steer', [], [], true);
  expect(sessionRuntime.feed.items[0].voice).toBe(true);
});
it('a failed idle prompt rolls the optimistic item and status back, then rethrows', async () => {
  vi.spyOn(api, 'prompt').mockRejectedValue(new Error('boom'));
  await expect(sendPrompt('hello', [])).rejects.toThrow('boom');
  expect(sessionRuntime.feed.items).toEqual([]);
  expect(sessionRuntime.feed.status).toBe('idle');
  expect(sessionRuntime.statuses.s1).toBe('idle');
  expect(sessionRuntime.inFlightSends).toBe(0);
});

it('a failed steer keeps the working status', async () => {
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  vi.spyOn(api, 'steer').mockRejectedValue(new Error('nope'));
  await expect(sendPrompt('more', [])).rejects.toThrow('nope');
  expect(sessionRuntime.feed.items).toEqual([]);
  expect(sessionRuntime.feed.status).toBe('working');
});

it('a failed send for a session no longer selected leaves the feed alone', async () => {
  const gate = deferred();
  vi.spyOn(api, 'prompt').mockImplementation(async () => { await gate.promise; return undefined; });
  const pending = sendPrompt('hello', []);
  sessionRuntime.selected = 's2';
  const feed = sessionRuntime.feed;
  gate.reject(new Error('late'));
  await expect(pending).rejects.toThrow('late');
  expect(sessionRuntime.feed).toBe(feed);
});

it('sendDraft creates the session, navigates immediately, and leaves the prompt pending', async () => {
  const created = makeSession('s-new');
  const create = vi.spyOn(api, 'createSession').mockResolvedValue(created as never);
  const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
  const go = vi.fn(async () => {});
  localStorage.setItem('wick-loop:draft:draft:p1', 'stale');
  await sendDraft({ projectId: 'p1', model: 'm1', text: 'hi', files: [], thoughtLevel: 'high', go });
  expect(create).toHaveBeenCalledWith('p1', undefined, 'm1', 'high');
  expect(prompt).not.toHaveBeenCalled();
  expect(sessionRuntime.sessions[0]).toEqual(created);
  expect(sessionRuntime.statuses['s-new']).toBe('working');
  expect(localStorage.getItem('wick-loop:draft:draft:p1')).toBeNull();
  expect(go).toHaveBeenCalledWith('/p/p1/s/s-new');
  expect(takePendingDraftPrompt('other')).toBeNull();
  expect(takePendingDraftPrompt('s-new')).toEqual({ sessionId: 's-new', text: 'hi', images: [], documents: [] });
  expect(takePendingDraftPrompt('s-new')).toBeNull();
});

it('sendPrompt submits a prepared prompt asynchronously without re-encoding', async () => {
  const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
  await sendPrompt('hello', [], { async: true, prepared: { images: [], documents: [] } });
  expect(prompt).toHaveBeenCalledWith('s1', 'hello', [], [], { async: true });
});

it('sendDraft validates the project and model before any request', async () => {
  const create = vi.spyOn(api, 'createSession');
  const go = vi.fn(async () => {});
  await expect(sendDraft({ projectId: undefined, model: 'm1', text: 'x', files: [], thoughtLevel: '', go })).rejects.toThrow('Choose a Project first.');
  await expect(sendDraft({ projectId: 'p1', model: '', text: 'x', files: [], thoughtLevel: '', go })).rejects.toThrow('Choose a model first.');
  expect(create).not.toHaveBeenCalled();
});

it('cancel idles the feed and status immediately and rolls back on failure', async () => {
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  sessionRuntime.statuses = { s1: 'working' };
  const gate = deferred();
  const cancelApi = vi.spyOn(api, 'cancel').mockImplementation(async () => {
    await gate.promise;
    return undefined as never;
  });
  const pending = cancel();
  expect(cancelApi).toHaveBeenCalledWith('s1');
  expect(sessionRuntime.feed.status).toBe('idle');
  expect(sessionRuntime.statuses.s1).toBe('idle');
  gate.resolve();
  await pending;

  cancelApi.mockRejectedValue(new Error('cannot cancel'));
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  sessionRuntime.statuses = { s1: 'working' };
  await cancel();
  expect(sessionRuntime.feed.status).toBe('working');
  expect(sessionRuntime.statuses.s1).toBe('working');
  expect(sessionRuntime.error).toBe('cannot cancel');

  sessionRuntime.selected = null;
  cancelApi.mockClear();
  await cancel();
  expect(cancelApi).not.toHaveBeenCalled();
});

it('cancel does not clobber a newly selected session feed while pending or failing', async () => {
  const gate = deferred();
  vi.spyOn(api, 'cancel').mockImplementation(async () => { await gate.promise; return undefined as never; });
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  sessionRuntime.statuses = { s1: 'working', s2: 'working' };
  const pending = cancel();
  expect(sessionRuntime.statuses.s1).toBe('idle');
  sessionRuntime.selected = 's2';
  sessionRuntime.feed = { items: [], status: 'working', usage: null };
  gate.reject(new Error('late failure'));
  await pending;
  expect(sessionRuntime.feed.status).toBe('working');
  expect(sessionRuntime.statuses.s1).toBe('working');
  expect(sessionRuntime.statuses.s2).toBe('working');
  expect(sessionRuntime.error).toBe('late failure');
});

it('a failed idle send keeps the working status while a queued steer is in flight', async () => {
  const gate = deferred();
  vi.spyOn(api, 'prompt').mockImplementation(async () => { await gate.promise; throw new Error('first failed'); });
  const steer = vi.spyOn(api, 'steer').mockResolvedValue(undefined as never);
  const first = sendPrompt('one', []);
  const second = sendPrompt('two', []);
  gate.resolve();
  await expect(first).rejects.toThrow('first failed');
  await second;
  expect(steer).toHaveBeenCalledWith('s1', 'two', [], []);
  expect(sessionRuntime.feed.status).toBe('working');
  expect(sessionRuntime.statuses.s1).toBe('working');
  expect(sessionRuntime.feed.items.map((item) => item.kind)).toEqual(['steer']);
});

it('sendDraft carries the voice flag and clears the draft voice key', async () => {
  const created = makeSession('s-voice');
  vi.spyOn(api, 'createSession').mockResolvedValue(created as never);
  const go = vi.fn(async () => {});
  localStorage.setItem('wick-loop:draft-voice:draft:p1', '1');
  await sendDraft({ projectId: 'p1', model: 'm1', text: 'spoken', files: [], thoughtLevel: '', voice: true, go });
  expect(localStorage.getItem('wick-loop:draft-voice:draft:p1')).toBeNull();
  expect(takePendingDraftPrompt('s-voice')).toEqual({ sessionId: 's-voice', text: 'spoken', images: [], documents: [], voice: true });
});
