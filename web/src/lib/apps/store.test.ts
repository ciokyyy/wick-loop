import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { Session } from '$lib/api/types';
import { addAppSession, appsStore, loadAppSessions, updateAppSession } from './store.svelte';

const makeSession = (id: string, projectId = 'ap1', title = `Session ${id}`): Session => ({
  id,
  projectId,
  title,
  model: 'gemini-3.8-flash',
  thoughtLevel: '',
  parentId: null,
  createdAt: 1,
  updatedAt: 1
});

afterEach(() => {
  vi.restoreAllMocks();
  appsStore.sessions = {};
  appsStore.statuses = {};
});

describe('apps store session cache', () => {
  it('dedupes in-flight loadAppSessions calls and reloads after settling', async () => {
    let resolveFirst!: (value: { sessions: Session[]; total: number; hasMore: boolean }) => void;
    const first = new Promise<{ sessions: Session[]; total: number; hasMore: boolean }>((resolve) => {
      resolveFirst = resolve;
    });
    const list = vi.spyOn(api, 'listSessionsPage')
      .mockReturnValueOnce(first as never)
      .mockResolvedValueOnce({ sessions: [makeSession('s2')], total: 1, hasMore: false } as never);

    const a = loadAppSessions('ap1');
    const b = loadAppSessions('ap1');
    expect(a).toBe(b);
    expect(list).toHaveBeenCalledTimes(1);
    expect(list).toHaveBeenCalledWith({ projectId: 'ap1', limit: 200 });

    resolveFirst({ sessions: [makeSession('s1')], total: 1, hasMore: false });
    await a;
    expect(appsStore.sessions.ap1.map((session) => session.id)).toEqual(['s1']);

    await loadAppSessions('ap1');
    expect(list).toHaveBeenCalledTimes(2);
    expect(appsStore.sessions.ap1.map((session) => session.id)).toEqual(['s2']);
  });

  it('keeps concurrent project loads isolated', async () => {
    let resolveA!: (value: { sessions: Session[]; total: number; hasMore: boolean }) => void;
    let resolveB!: (value: { sessions: Session[]; total: number; hasMore: boolean }) => void;
    const pendingA = new Promise<{ sessions: Session[]; total: number; hasMore: boolean }>((resolve) => {
      resolveA = resolve;
    });
    const pendingB = new Promise<{ sessions: Session[]; total: number; hasMore: boolean }>((resolve) => {
      resolveB = resolve;
    });
    vi.spyOn(api, 'listSessionsPage')
      .mockReturnValueOnce(pendingA as never)
      .mockReturnValueOnce(pendingB as never);

    const a = loadAppSessions('ap-a');
    const b = loadAppSessions('ap-b');
    resolveB({ sessions: [makeSession('sb', 'ap-b')], total: 1, hasMore: false });
    await b;
    resolveA({ sessions: [makeSession('sa', 'ap-a')], total: 1, hasMore: false });
    await a;

    expect(appsStore.sessions['ap-a'].map((session) => session.id)).toEqual(['sa']);
    expect(appsStore.sessions['ap-b'].map((session) => session.id)).toEqual(['sb']);
  });

  it('adds sessions at the front without duplicates and updates matching sessions in place', () => {
    const one = makeSession('s1');
    const two = makeSession('s2');
    appsStore.sessions = { ap1: [one] };
    addAppSession('ap1', two);
    addAppSession('ap1', { ...one, title: 'Updated one' });
    expect(appsStore.sessions.ap1.map((session) => session.id)).toEqual(['s1', 's2']);
    expect(appsStore.sessions.ap1[0].title).toBe('Updated one');

    updateAppSession('ap1', { ...two, title: 'Updated two' });
    expect(appsStore.sessions.ap1.map((session) => session.title)).toEqual(['Updated one', 'Updated two']);
    updateAppSession('ap1', makeSession('missing'));
    expect(appsStore.sessions.ap1.map((session) => session.id)).toEqual(['s1', 's2']);
  });
});
