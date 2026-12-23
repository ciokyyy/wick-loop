import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import { waitFor } from '@testing-library/svelte';
import { api } from '$lib/api';
import type { Session, SessionEvent } from '$lib/api/types';
import { appsStore } from '$lib/apps/store.svelte';
import { createHostApiBlocks } from './blocks';
import { sessionRuntime } from './blockRuntime';
import type { BlockKind } from './hostApi';

class FakeEventSource {
  static instances: FakeEventSource[] = [];
  url: string;
  onmessage: ((message: MessageEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  listeners = new Map<string, Array<(message: MessageEvent) => void>>();
  closed = false;
  constructor(url: string) {
    this.url = url;
    FakeEventSource.instances.push(this);
  }
  addEventListener(type: string, listener: (message: MessageEvent) => void) {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }
  emit(type: string, payload: unknown) {
    const event = { data: JSON.stringify(payload) } as MessageEvent;
    if (type === 'message') {
      this.onmessage?.(event);
      return;
    }
    for (const listener of this.listeners.get(type) ?? []) listener(event);
  }
  close() {
    this.closed = true;
  }
}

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

const makeEvent = (seq: number, sessionId: string, kind: SessionEvent['kind'], data: Record<string, unknown> = {}): SessionEvent => ({
  v: 1,
  seq,
  sessionId,
  kind,
  at: Date.now() + seq,
  data
});

const stops: Array<() => void> = [];

function mountBlock(kind: BlockKind, props: Record<string, unknown> = {}, navigate = vi.fn(async () => {})) {
  const host = document.createElement('div');
  document.body.append(host);
  const root = host.attachShadow({ mode: 'open' });
  const target = document.createElement('div');
  root.append(target);
  const cleanups = new Set<() => void>();
  const blocks = createHostApiBlocks({ pluginId: 'smoke-app-custom', appProjectId: 'ap1', cleanups, navigate });
  const stop = blocks.mount(target, kind, props);
  stops.push(stop);
  return { root, target, navigate, blocks, cleanups };
}

function setInput(textarea: HTMLTextAreaElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set;
  setter?.call(textarea, value);
  textarea.dispatchEvent(new Event('input', { bubbles: true }));
}

beforeEach(() => {
  FakeEventSource.instances = [];
  vi.stubGlobal('EventSource', FakeEventSource);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    cb(performance.now());
    return 1;
  });
  vi.stubGlobal('cancelAnimationFrame', () => {});
  sessionRuntime.reset();
  appsStore.apps = [];
  appsStore.sessions = {};
  appsStore.statuses = {};
});

afterEach(() => {
  for (const stop of stops.splice(0)) stop();
  sessionRuntime.reset();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

describe('BlockNewSessionButton', () => {
  it('creates an App Session, adds it to the store, and picks it', async () => {
    const created = makeSession('s-new');
    const create = vi.spyOn(api, 'createSession').mockResolvedValue(created as never);
    const onselect = vi.fn();
    const { root } = mountBlock('newSessionButton', { label: 'Start chat', onselect });
    await tick();
    const button = root.querySelector('[part="new-session-button"]') as HTMLButtonElement;
    expect(button.textContent).toContain('Start chat');
    button.click();
    await waitFor(() => expect(onselect).toHaveBeenCalledWith('s-new'));
    expect(create).toHaveBeenCalledWith('ap1', undefined, sessionRuntime.settings.default_model);
    expect(appsStore.sessions.ap1?.[0].id).toBe('s-new');
  });

  it('navigates to the new App Session route when no onselect is supplied', async () => {
    vi.spyOn(api, 'createSession').mockResolvedValue(makeSession('s-nav') as never);
    const navigate = vi.fn(async () => {});
    const { root } = mountBlock('newSessionButton', {}, navigate);
    await tick();
    (root.querySelector('[part="new-session-button"]') as HTMLButtonElement).click();
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/apps/smoke-app-custom/s/s-nav'));
  });

  it('shows an inline error when creation fails', async () => {
    vi.spyOn(api, 'createSession').mockRejectedValue(new Error('create failed'));
    const onselect = vi.fn();
    const { root } = mountBlock('newSessionButton', { onselect });
    await tick();
    (root.querySelector('[part="new-session-button"]') as HTMLButtonElement).click();
    await waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain('create failed'));
    expect(onselect).not.toHaveBeenCalled();
  });
});

describe('BlockSessionList', () => {
  it('renders rows, selected state, status dots, and picks a row', async () => {
    const sessions = [makeSession('s1'), makeSession('s2')];
    appsStore.sessions = { ap1: sessions };
    appsStore.statuses = { s1: 'working' };
    const list = vi.spyOn(api, 'listSessionsPage').mockResolvedValue({ sessions, total: 2, hasMore: false } as never);
    const onselect = vi.fn();
    const { root } = mountBlock('sessionList', { sessionId: 's1', onselect });
    await waitFor(() => expect(root.querySelectorAll('[part="session-row"]')).toHaveLength(2));
    expect(list).toHaveBeenCalledWith({ projectId: 'ap1', limit: 200 });
    const rows = [...root.querySelectorAll('[part="session-row"]')] as HTMLButtonElement[];
    expect(rows[0].getAttribute('aria-current')).toBe('true');
    expect(rows[0].classList.contains('is-selected')).toBe(true);
    expect(rows[1].getAttribute('aria-current')).toBeNull();
    expect(rows[0].querySelector('.wick-block-dot')?.getAttribute('data-status')).toBe('working');
    expect(rows[1].querySelector('.wick-block-dot')?.getAttribute('data-status')).toBe('idle');
    expect(rows[0].textContent).toContain('Session s1');
    rows[1].click();
    expect(onselect).toHaveBeenCalledWith('s2');
  });

  it('navigates to the picked App Session when no onselect is supplied', async () => {
    const sessions = [makeSession('s1')];
    appsStore.sessions = { ap1: sessions };
    vi.spyOn(api, 'listSessionsPage').mockResolvedValue({ sessions, total: 1, hasMore: false } as never);
    const navigate = vi.fn(async () => {});
    const { root } = mountBlock('sessionList', {}, navigate);
    await waitFor(() => expect(root.querySelectorAll('[part="session-row"]')).toHaveLength(1));
    (root.querySelector('[part="session-row"]') as HTMLButtonElement).click();
    expect(navigate).toHaveBeenCalledWith('/apps/smoke-app-custom/s/s1');
  });
});

describe('BlockFeed', () => {
  it('formats user, assistant, tool, and error rows and loads earlier history', async () => {
    sessionRuntime.selected = 'as1';
    sessionRuntime.log = [makeEvent(3, 'as1', 'notice')];
    sessionRuntime.feed = {
      status: 'idle',
      usage: null,
      items: [
        { id: 'u1', kind: 'user', text: 'Hello user' },
        { id: 'a1', kind: 'assistant', text: 'Hello assistant' },
        { id: 't1', kind: 'tool', name: 'shell', output: 'tool output' },
        { id: 't2', kind: 'tool', tool: 'read', detail: 'file detail' },
        { id: 'e1', kind: 'error', text: 'Boom' },
        { id: 'blank', kind: 'assistant', text: '   ' }
      ]
    };
    const { root } = mountBlock('feed', { placeholder: 'Nothing here' });
    await tick();
    const rows = [...root.querySelectorAll('article')];
    expect(rows.map((row) => row.getAttribute('data-kind'))).toEqual(['user', 'assistant', 'tool', 'tool', 'error']);
    expect(rows[0].textContent).toContain('Hello user');
    expect(rows[0].querySelector('.wick-block-msg-label')).toBeNull();
    expect(rows[1].textContent).toContain('Hello assistant');
    expect(rows[2].querySelector('.wick-block-msg-label')?.textContent).toBe('shell');
    expect(rows[2].textContent).toContain('shell · tool output');
    expect(rows[3].querySelector('.wick-block-msg-label')?.textContent).toBe('read');
    expect(rows[3].textContent).toContain('read · file detail');
    expect(rows[4].querySelector('.wick-block-msg-label')?.textContent).toBe('error');
    expect(rows[4].textContent).toContain('Boom');
    const loadEarlier = vi.spyOn(sessionRuntime, 'loadEarlier').mockResolvedValue();
    (root.querySelector('.wick-block-feed-more') as HTMLButtonElement).click();
    expect(loadEarlier).toHaveBeenCalledTimes(1);
  });

  it('shows its placeholder when the feed is empty', async () => {
    sessionRuntime.feed = { status: 'idle', usage: null, items: [] };
    const { root } = mountBlock('feed', { placeholder: 'No messages yet.' });
    await tick();
    expect(root.querySelector('[part="feed"]')?.textContent).toContain('No messages yet.');
  });
});

describe('BlockSessionView and BlockFeed session binding', () => {
  it('renders the bound session while another session is selected', async () => {
    sessionRuntime.selected = 'other';
    sessionRuntime.feed = {
      status: 'idle',
      usage: null,
      items: [{ id: 'other-row', kind: 'user', text: 'Other session message' }]
    };
    const view = mountBlock('sessionView', { sessionId: 'as1', placeholder: 'Empty feed' });
    const feed = mountBlock('feed', { sessionId: 'as1', placeholder: 'Empty feed' });
    await waitFor(() => expect(FakeEventSource.instances.some((stream) => stream.url.includes('/sessions/as1/events'))).toBe(true));
    expect(view.root.textContent).not.toContain('Other session message');
    expect(feed.root.textContent).not.toContain('Other session message');
    const stream = FakeEventSource.instances.find((item) => item.url.includes('/sessions/as1/events'));
    expect(stream).toBeTruthy();
    stream?.emit('message', makeEvent(2, 'as1', 'prompt', { text: 'Bound session message' }));
    stream?.emit('snapshot', { status: { state: 'idle' } });
    await waitFor(() => expect(view.root.textContent).toContain('Bound session message'));
    await waitFor(() => expect(feed.root.textContent).toContain('Bound session message'));
    expect(sessionRuntime.selected).toBe('as1');
    const textarea = view.root.querySelector('textarea') as HTMLTextAreaElement;
    expect(textarea.placeholder).toBe('Send a message…');
  });
});

describe('BlockComposer', () => {
  it('submits on Enter but not on Shift+Enter and clears the input', async () => {
    sessionRuntime.selected = 'as1';
    sessionRuntime.feed = { status: 'idle', usage: null, items: [] };
    const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
    const { root } = mountBlock('composer', { sessionId: 'as1' });
    await tick();
    const textarea = root.querySelector('textarea') as HTMLTextAreaElement;
    setInput(textarea, 'hello there');
    await tick();
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey: true, bubbles: true, cancelable: true }));
    await tick();
    expect(prompt).not.toHaveBeenCalled();
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await waitFor(() => expect(prompt).toHaveBeenCalledWith('as1', 'hello there', [], []));
    await waitFor(() => expect(textarea.value).toBe(''));
  });

  it('shows Stop while working and cancels the active session', async () => {
    sessionRuntime.selected = 'as1';
    sessionRuntime.feed = { status: 'working', usage: null, items: [] };
    sessionRuntime.statuses = { as1: 'working' };
    const cancel = vi.spyOn(api, 'cancel').mockResolvedValue(undefined as never);
    const { root } = mountBlock('composer', { sessionId: 'as1' });
    await tick();
    const stop = root.querySelector('button[data-action="cancel"]') as HTMLButtonElement;
    expect(stop.textContent).toContain('Stop');
    stop.click();
    await waitFor(() => expect(cancel).toHaveBeenCalledWith('as1'));
  });

  it('shows an inline error and keeps the text when sending fails', async () => {
    sessionRuntime.selected = 'as1';
    sessionRuntime.feed = { status: 'idle', usage: null, items: [] };
    vi.spyOn(api, 'prompt').mockRejectedValue(new Error('send failed'));
    const { root } = mountBlock('composer', { sessionId: 'as1' });
    await tick();
    const textarea = root.querySelector('textarea') as HTMLTextAreaElement;
    setInput(textarea, 'keep me');
    await tick();
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain('send failed'));
    expect(textarea.value).toBe('keep me');
  });
});

describe('hostApi.blocks validation', () => {
  it('rejects invalid targets, unknown kinds, invalid props, and foreign sessions', () => {
    const { blocks } = mountBlock('feed');
    const target = document.createElement('div');
    expect(() => blocks.mount(document.createTextNode('text') as unknown as Element, 'feed')).toThrow('Block target must be an Element');
    expect(() => blocks.mount(target, 'bogus' as BlockKind)).toThrow('Unknown block kind: bogus');
    expect(() => blocks.mount(target, 'feed', null as unknown as Record<string, unknown>)).toThrow('Block props must be an object');
    expect(() => blocks.mount(target, 'feed', [] as unknown as Record<string, unknown>)).toThrow('Block props must be an object');

    const foreign = makeSession('s-foreign', 'other');
    sessionRuntime.sessions = [foreign];
    expect(() => blocks.mount(target, 'feed', { sessionId: 's-foreign' })).toThrow('does not belong to this App');
    sessionRuntime.sessions = [];
    sessionRuntime.selectedSession = foreign;
    expect(() => blocks.mount(target, 'composer', { sessionId: 's-foreign' })).toThrow('does not belong to this App');
    sessionRuntime.selectedSession = null;
  });
});
