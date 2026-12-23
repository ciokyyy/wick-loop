import { afterEach, describe, expect, it, vi } from 'vitest';
import { createHostApi } from './hostApi';
import {
  loadPluginCss,
  mountExternalPlugin,
  normalizePluginAssetUrl,
  type PluginModule
} from './runtime';

function mockResponse(body: string) {
  return { ok: true, status: 200, text: async () => body } as Response;
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  document.documentElement.removeAttribute('data-theme');
  sessionStorage.clear();
});

describe('normalizePluginAssetUrl', () => {
  it('scopes relative paths and busts generation', () => {
    expect(normalizePluginAssetUrl('demo-panel', 'ui/panel.mjs', 4)).toBe(
      '/ext/demo-panel/ui/panel.mjs?v=4'
    );
    expect(normalizePluginAssetUrl('demo-panel', '/ui/panel.css', 2)).toBe(
      '/ext/demo-panel/ui/panel.css?v=2'
    );
  });

  it('rejects traversal and external urls', () => {
    for (const bad of ['../secret.js', 'ui/../secret.js', 'https://evil.test/a.js', '//evil.test/a.js', 'data:text/javascript,alert(1)', 'ui\\panel.js']) {
      expect(() => normalizePluginAssetUrl('demo-panel', bad, 1)).toThrow();
    }
  });
});

describe('loadPluginCss', () => {
  it('constructs a stylesheet and tolerates empty css', async () => {
    const sheet = await loadPluginCss('/ext/demo-panel/ui/panel.css', async () => mockResponse(':host { color: red; }'));
    expect(sheet).toBeInstanceOf(CSSStyleSheet);
    expect(sheet.cssRules.length).toBe(1);
    const empty = await loadPluginCss('/ext/demo-panel/ui/empty.css', async () => mockResponse(''));
    expect(empty).toBeInstanceOf(CSSStyleSheet);
    expect(empty.cssRules.length).toBe(0);
  });

  it('rejects failed responses', async () => {
    const bad = { ok: false, status: 404, text: async () => '' } as Response;
    await expect(loadPluginCss('/ext/demo-panel/ui/panel.css', async () => bad)).rejects.toThrow('404');
  });
});

describe('mountExternalPlugin', () => {
  it('creates an open shadow root and applies adopted stylesheets before mount', async () => {
    const host = document.createElement('div');
    document.body.append(host);
    const fetcher = vi.fn(async () => mockResponse(':host { color: red; }'));
    let sheetCountAtMount = -1;
    let seenRoot: ShadowRoot | null = null;
    let seenHost: Node | null = null;
    const unmount = vi.fn();
    const importer = vi.fn(async (): Promise<PluginModule> => ({
      mount(root, api) {
        seenRoot = root;
        seenHost = root.host;
        sheetCountAtMount = root.adoptedStyleSheets.length;
        expect(api.apiBase).toBe('/ext/demo-panel');
        const span = document.createElement('span');
        span.textContent = 'mounted';
        root.append(span);
        return unmount;
      }
    }));
    const handle = await mountExternalPlugin(
      host,
      { pluginId: 'demo-panel', entry: 'ui/panel.mjs', css: 'ui/panel.css', generation: 3 },
      { importer, fetcher }
    );
    expect(host.shadowRoot?.mode).toBe('open');
    expect(seenRoot).toBe(host.shadowRoot);
    expect(seenHost).toBe(host);
    expect(sheetCountAtMount).toBe(3);
    expect(host.shadowRoot?.textContent).toBe('mounted');
    expect(host.shadowRoot?.adoptedStyleSheets).toHaveLength(3);
    expect(importer).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.mjs?v=3');
    expect(fetcher).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.css?v=3');
    handle.unmount();
  });

  it('reuses an existing open shadow root', async () => {
    const host = document.createElement('div');
    const existing = host.attachShadow({ mode: 'open' });
    const importer = vi.fn(async (): Promise<PluginModule> => ({
      mount(root) {
        expect(root).toBe(existing);
        root.textContent = 'reused';
      }
    }));
    const handle = await mountExternalPlugin(
      host,
      { pluginId: 'demo-panel', entry: 'ui/panel.mjs', generation: 1 },
      { importer }
    );
    expect(handle.shadowRoot).toBe(existing);
    expect(existing.textContent).toBe('reused');
    handle.unmount();
  });

  it('unmounts plugin, clears shadow root and tears down hostApi subscriptions', async () => {
    const host = document.createElement('div');
    document.body.append(host);
    const unsubSession = vi.fn();
    const disconnect = vi.spyOn(MutationObserver.prototype, 'disconnect');
    const pluginUnmount = vi.fn();
    const importer = vi.fn(async (): Promise<PluginModule> => ({
      mount(root, api) {
        root.innerHTML = '<span>live</span>';
        api.session.subscribe(() => {});
        api.theme.subscribe(() => {});
        return pluginUnmount;
      }
    }));
    const handle = await mountExternalPlugin(
      host,
      {
        pluginId: 'demo-panel',
        entry: 'ui/panel.mjs',
        generation: 1,
        hostApiOptions: { subscribeSession: () => unsubSession }
      },
      { importer }
    );
    expect(host.shadowRoot?.childNodes.length).toBe(1);
    handle.unmount();
    handle.unmount();
    expect(pluginUnmount).toHaveBeenCalledTimes(1);
    expect(host.shadowRoot?.childNodes.length).toBe(0);
    expect(host.shadowRoot?.adoptedStyleSheets).toHaveLength(0);
    expect(unsubSession).toHaveBeenCalledTimes(1);
    expect(disconnect).toHaveBeenCalled();
  });

  it('aborts in-flight loads so stale modules never mount', async () => {
    const host = document.createElement('div');
    document.body.append(host);
    const controller = new AbortController();
    let resolveImport!: (module: PluginModule) => void;
    const importer = vi.fn(
      () => new Promise<PluginModule>((resolve) => { resolveImport = resolve; })
    );
    const pending = mountExternalPlugin(
      host,
      { pluginId: 'demo-panel', entry: 'ui/panel.mjs', generation: 1, signal: controller.signal },
      { importer }
    );
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' });
    const staleMount = vi.fn();
    resolveImport({ mount: staleMount });
    await Promise.resolve();
    await Promise.resolve();
    expect(staleMount).not.toHaveBeenCalled();
    expect(host.shadowRoot).toBeNull();
  });

  it('cleans up when plugin mount throws', async () => {
    const host = document.createElement('div');
    document.body.append(host);
    const unsubSession = vi.fn();
    const importer = vi.fn(async (): Promise<PluginModule> => ({
      mount(root, api) {
        root.textContent = 'partial';
        api.session.subscribe(() => {});
        throw new Error('boom');
      }
    }));
    await expect(
      mountExternalPlugin(
        host,
        {
          pluginId: 'demo-panel',
          entry: 'ui/panel.mjs',
          generation: 1,
          hostApiOptions: { subscribeSession: () => unsubSession }
        },
        { importer }
      )
    ).rejects.toThrow('boom');
    expect(host.shadowRoot?.childNodes.length).toBe(0);
    expect(host.shadowRoot?.adoptedStyleSheets).toHaveLength(0);
    expect(unsubSession).toHaveBeenCalledTimes(1);
  });
});

describe('createHostApi', () => {
  it('scopes fetch and rejects traversal or external urls', async () => {
    const api = createHostApi({ pluginId: 'demo-panel' });
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue(mockResponse('ok'));
    expect(api.apiBase).toBe('/ext/demo-panel');
    await api.fetch('data.json?x=1');
    await api.fetch('/health');
    expect(fetchSpy.mock.calls[0][0]).toBe('/ext/demo-panel/data.json?x=1');
    expect(fetchSpy.mock.calls[1][0]).toBe('/ext/demo-panel/health');
    for (const bad of ['../secret', 'data/../secret', 'https://evil.test/x', '//evil.test/x', 'data\\x']) {
      await expect(api.fetch(bad)).rejects.toThrow();
    }
  });

  it('builds ws and wss urls under the plugin scope', () => {
    const api = createHostApi({ pluginId: 'demo-panel' });
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    expect(api.wsUrl('/events?x=1')).toBe(`${proto}//${window.location.host}/ext/demo-panel/events?x=1`);
    vi.stubGlobal('location', { protocol: 'https:', host: 'wick.test' });
    expect(api.wsUrl('socket')).toBe('wss://wick.test/ext/demo-panel/socket');
    vi.stubGlobal('location', { protocol: 'http:', host: 'wick.test' });
    expect(api.wsUrl('socket')).toBe('ws://wick.test/ext/demo-panel/socket');
  });

  it('round-trips plugin state in sessionStorage', () => {
    const api = createHostApi({ pluginId: 'demo-panel' });
    api.state.set({ count: 2, nested: { ok: true } });
    expect(sessionStorage.getItem('wick:plugin-state:demo-panel')).toBe('{"count":2,"nested":{"ok":true}}');
    expect(api.state.get<{ count: number; nested: { ok: boolean } }>()).toEqual({ count: 2, nested: { ok: true } });
    sessionStorage.setItem('wick:plugin-state:demo-panel', '{broken');
    expect(api.state.get()).toBeNull();
    sessionStorage.removeItem('wick:plugin-state:demo-panel');
    expect(api.state.get()).toBeNull();
  });

  it('exposes session, theme, composer and panel callbacks', async () => {
    const unsub = vi.fn();
    const addContext = vi.fn();
    const removeContext = vi.fn();
    const close = vi.fn();
    const api = createHostApi({
      pluginId: 'demo-panel',
      session: { id: 's1', projectId: 'p1' },
      subscribeSession: () => unsub,
      composer: { addContext, removeContext },
      panel: { close }
    });
    expect(api.session.id).toBe('s1');
    expect(api.session.projectId).toBe('p1');
    const seen: Array<{ id: string | null; projectId: string | null }> = [];
    const stop = api.session.subscribe((state) => seen.push(state));
    expect(seen).toEqual([{ id: 's1', projectId: 'p1' }]);
    stop();
    expect(unsub).toHaveBeenCalledTimes(1);
    api.composer.addContext({ id: 'c1', label: 'Chip', content: 'x' });
    api.composer.removeContext('c1');
    api.panel.close();
    expect(addContext).toHaveBeenCalledWith({ id: 'c1', label: 'Chip', content: 'x' });
    expect(removeContext).toHaveBeenCalledWith('c1');
    expect(close).toHaveBeenCalledTimes(1);
    expect(api.theme.current()).toBe('dark');
    const themes: string[] = [];
    const stopTheme = api.theme.subscribe((theme) => themes.push(theme));
    document.documentElement.setAttribute('data-theme', 'light');
    await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(themes[0]).toBe('dark');
    expect(themes[themes.length - 1]).toBe('light');
    expect(api.theme.current()).toBe('light');
    stopTheme();
  });
});
