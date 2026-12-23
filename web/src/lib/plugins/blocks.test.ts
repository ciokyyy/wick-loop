import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { tick } from 'svelte';
import { api } from '$lib/api';
import { appsStore } from '$lib/apps/store.svelte';
import { applyWickStyles, WICK_BLOCKS_STYLES, WICK_STYLES } from '$lib/design-system/styles';
import { createHostApiBlocks } from './blocks';
import { mountExternalPlugin, type PluginModule } from './runtime';
import type { BlockKind } from './hostApi';
import { sessionRuntime } from './blockRuntime';

const appSession = {
  id: 'as1',
  projectId: 'ap1',
  title: 'App session one',
  model: 'gemini-3.8-flash',
  thoughtLevel: '',
  createdAt: 1,
  updatedAt: 1
};

const foreignSession = { ...appSession, id: 's-foreign', projectId: 'other' };

class FakeEventSource {
  onmessage: ((message: MessageEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  addEventListener() {}
  close() {}
}

beforeEach(() => {
  vi.stubGlobal('EventSource', FakeEventSource);
  sessionRuntime.reset();
});

afterEach(() => {
  sessionRuntime.reset();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  appsStore.apps = [];
  appsStore.statuses = {};
  appsStore.sessions = {};
  appsStore.loading = false;
  appsStore.loaded = false;
  appsStore.error = null;
});

describe('applyWickStyles', () => {
  it('keeps an external plugin stylesheet and appends Wick and block sheets', () => {
    const host = document.createElement('div');
    const root = host.attachShadow({ mode: 'open' });
    const pluginSheet = new CSSStyleSheet();
    pluginSheet.replaceSync(':host { color: red; }');
    root.adoptedStyleSheets = [pluginSheet];
    applyWickStyles(root);
    expect(root.adoptedStyleSheets).toContain(pluginSheet);
    expect(root.adoptedStyleSheets).toHaveLength(3);
    applyWickStyles(root, [pluginSheet]);
    expect(root.adoptedStyleSheets).toHaveLength(3);
    expect(WICK_STYLES.length).toBeGreaterThan(100);
    expect(WICK_BLOCKS_STYLES).toContain('.wick-block-new');
    expect(WICK_BLOCKS_STYLES).toContain('wick-block-composer');
  });
});

describe('hostApi.blocks', () => {
  it('mounts and unmounts every BlockKind inside a ShadowRoot', async () => {
    vi.spyOn(api, 'listSessionsPage').mockResolvedValue({ sessions: [], total: 0, hasMore: false } as never);
    const host = document.createElement('div');
    document.body.append(host);
    const root = host.attachShadow({ mode: 'open' });
    const cleanups = new Set<() => void>();
    const blocks = createHostApiBlocks({ pluginId: 'smoke-app-custom', appProjectId: 'ap1', cleanups });
    const kinds: BlockKind[] = ['sessionList', 'sessionView', 'feed', 'composer', 'newSessionButton'];
    const stops = kinds.map((kind) => {
      const target = document.createElement('div');
      target.dataset.kind = kind;
      root.append(target);
      return blocks.mount(target, kind, { label: `label-${kind}`, placeholder: `empty-${kind}` });
    });
    await tick();
    expect(root.querySelector('[part="session-list"]')).toBeTruthy();
    expect(root.querySelector('[part="session-row"]')).toBeNull();
    expect(root.querySelector('[part="session-view"]')).toBeTruthy();
    expect(root.querySelector('[part="feed"]')).toBeTruthy();
    expect(root.querySelector('[part="composer"]')).toBeTruthy();
    expect(root.querySelector('[part="new-session-button"]')).toBeTruthy();
    expect(root.textContent).toContain('label-newSessionButton');
    expect(root.textContent).toContain('empty-feed');
    expect(cleanups.size).toBe(5);
    for (const stop of stops) stop();
    await tick();
    expect(root.querySelector('[part="session-list"]')).toBeNull();
    expect(root.querySelector('[part="session-view"]')).toBeNull();
    expect(root.querySelector('[part="feed"]')).toBeNull();
    expect(root.querySelector('[part="composer"]')).toBeNull();
    expect(root.querySelector('[part="new-session-button"]')).toBeNull();
    expect(cleanups.size).toBe(0);
  });

  it('rejects non-App plugins and foreign Projects or Sessions', async () => {
    const target = document.createElement('div');
    const plain = createHostApiBlocks({ pluginId: 'plain-plugin', cleanups: new Set() });
    expect(() => plain.mount(target, 'feed')).toThrow('only available to App plugins');
    const blocks = createHostApiBlocks({ pluginId: 'smoke-app-custom', appProjectId: 'ap1', cleanups: new Set() });
    expect(() => blocks.mount(target, 'feed', { projectId: 'other' })).toThrow('does not belong to this App');
    appsStore.sessions = { other: [foreignSession] };
    expect(() => blocks.mount(target, 'composer', { sessionId: 's-foreign' })).toThrow('does not belong to this App');
    expect(() => blocks.mount(target, 'feed', { sessionId: 's-foreign' })).toThrow('does not belong to this App');
    vi.spyOn(api, 'listSessionsPage').mockResolvedValue({ sessions: [appSession], total: 1, hasMore: false } as never);
    appsStore.sessions = { ap1: [appSession] };
    const stop = blocks.mount(target, 'feed', { sessionId: 'as1' });
    await tick();
    expect(target.querySelector('[part="feed"]')).toBeTruthy();
    stop();
    await tick();
    expect(target.querySelector('[part="feed"]')).toBeNull();
  });

  it('cleans mounted blocks up when the plugin unmounts', async () => {
    const holder: { target: HTMLElement | null } = { target: null };
    const importer = vi.fn(async (): Promise<PluginModule> => ({
      mount(root, hostApi) {
        const target = document.createElement('div');
        document.body.append(target);
        holder.target = target;
        const label = document.createElement('span');
        label.textContent = 'plugin mounted';
        root.append(label);
        hostApi.blocks?.mount(target, 'newSessionButton', { label: 'Cleanup test' });
      }
    }));
    const host = document.createElement('div');
    document.body.append(host);
    const handle = await mountExternalPlugin(
      host,
      {
        pluginId: 'smoke-app-custom',
        entry: 'ui/app.mjs',
        generation: 1,
        hostApiOptions: { appProjectId: 'ap1' }
      },
      { importer }
    );
    await tick();
    expect(holder.target?.querySelector('[part="new-session-button"]')).toBeTruthy();
    expect(host.shadowRoot?.adoptedStyleSheets.length).toBeGreaterThanOrEqual(2);
    handle.unmount();
    await tick();
    expect(holder.target?.querySelector('[part="new-session-button"]')).toBeNull();
    expect(host.shadowRoot?.adoptedStyleSheets).toHaveLength(0);
  });
});
