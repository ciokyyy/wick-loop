import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { PluginStatusDto } from '$lib/api/types';
import { syncExternalPluginSlots } from '$lib/plugins/builtins';
import {
  addComposerContext,
  clearComposerContext,
  clearPluginComposerContext,
  composerContextChips,
  removeComposerContext,
  resolveSlot,
  type ComposerContextChip
} from '$lib/plugins/slots.svelte';
import Composer from '$lib/components/Composer.svelte';
import SessionSplitPane from '$lib/components/SessionSplitPane.svelte';
import manifestRaw from './__fixtures__/demo-panel/plugin.json?raw';
import panelCss from './__fixtures__/demo-panel/panel.css?raw';
import panelSource from './__fixtures__/demo-panel/panel.mjs?raw';
import { pluginStore, refreshPlugins } from '$lib/plugins/store.svelte';
type PluginModule = {
  mount(root: ShadowRoot, hostApi: unknown): (() => void) | void;
};

const runtimeMocks = vi.hoisted(() => ({
  importer: vi.fn(),
  fetcher: vi.fn()
}));

vi.mock('$lib/plugins/runtime', async (importOriginal) => {
  const actual = (await importOriginal()) as {
    mountExternalPlugin: (
      hostEl: Element,
      opts: unknown,
      deps?: Record<string, unknown>
    ) => unknown;
  };
  return {
    ...actual,
    mountExternalPlugin: (
      hostEl: Element,
      opts: unknown,
      deps?: Record<string, unknown>
    ) => actual.mountExternalPlugin(hostEl, opts, {
      ...(deps ?? {}),
      importer: runtimeMocks.importer,
      fetcher: runtimeMocks.fetcher
    })
  };
});

const manifest = JSON.parse(manifestRaw) as {
  id: string;
  server: { command: string[]; healthPath: string };
  ui: { entry: string; css: string; slots: Record<string, unknown>[] };
};

function demoPlugin(overrides: Partial<PluginStatusDto> = {}): PluginStatusDto {
  return {
    id: 'demo-panel',
    kind: 'external',
    enabled: true,
    devMode: false,
    active: true,
    state: 'running',
    generation: 1,
    error: null,
    manifest: {
      title: 'Demo Panel',
      version: '1.0.0',
      hasServer: true,
      hasDevUrl: false,
      hasMcp: false,
      ui: manifest.ui
    },
    ...overrides
  } as PluginStatusDto;
}

function toBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

let panelModule: Promise<PluginModule> | null = null;

function fixturePanel(): Promise<PluginModule> {
  if (!panelModule) {
    const url = `data:text/javascript;base64,${toBase64(panelSource)}`;
    panelModule = import(/* @vite-ignore */ url) as Promise<PluginModule>;
  }
  return panelModule;
}

let unmountCount = 0;
let mode: 'panel' | 'throw' = 'panel';

function installRuntime() {
  runtimeMocks.importer.mockImplementation(async (url: string) => {
    const version = new URL(url, 'http://localhost').searchParams.get('v') ?? '1';
    if (mode === 'throw') {
      return {
        mount() {
          throw new Error(`Demo panel failed on v${version}`);
        }
      } as PluginModule;
    }
    const base = await fixturePanel();
    return {
      mount(root: ShadowRoot, hostApi) {
        const unmount = base.mount(root, hostApi);
        if (version === '2') {
          const marker = document.createElement('span');
          marker.dataset.version = '2';
          marker.textContent = 'reloaded v2';
          root.append(marker);
        }
        return () => {
          unmountCount += 1;
          unmount?.();
        };
      }
    } as PluginModule;
  });
  runtimeMocks.fetcher.mockImplementation(async () => ({
    ok: true,
    status: 200,
    text: async () => panelCss
  }) as Response);
}

function jsonResponse(data: unknown): Response {
  return new Response(JSON.stringify(data), {
    status: 200,
    headers: { 'content-type': 'application/json' }
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  runtimeMocks.importer.mockReset();
  runtimeMocks.fetcher.mockReset();
  pluginStore.plugins = [];
  pluginStore.loaded = false;
  pluginStore.generation = 0;
  syncExternalPluginSlots([]);
  clearPluginComposerContext('demo-panel');
  clearComposerContext();
  localStorage.clear();
  sessionStorage.clear();
  document.body.innerHTML = '';
  panelModule = null;
  unmountCount = 0;
  mode = 'panel';
});

describe('demo-panel external plugin integration', () => {
  it('ships a Wave 1 manifest with Wave 2 ui slot declarations', () => {
    expect(manifest.id).toBe('demo-panel');
    expect(manifest.server.command).toEqual([
      'node',
      '${WICK_PLUGIN_DIR}/server.mjs',
      '--port',
      '${WICK_PLUGIN_PORT}'
    ]);
    expect(manifest.server.healthPath).toBe('/health');
    expect(manifest.ui.entry).toBe('ui/panel.mjs');
    expect(manifest.ui.css).toBe('ui/panel.css');
    expect(manifest.ui.slots[0]).toMatchObject({
      slot: 'session.rightPanel',
      id: 'demo-panel.inspector',
      label: 'Demo Inspector',
      icon: 'panel-right',
      defaultWidth: '50%',
      mobile: 'tab'
    });
  });

  it('lists, mounts, injects composer context, reloads, recovers and disables cleanup', async () => {
    installRuntime();
    vi.stubGlobal('fetch', vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      return jsonResponse(url.includes('/api/plugins') ? [demoPlugin()] : []);
    }));
    await refreshPlugins();
    expect(pluginStore.loaded).toBe(true);
    syncExternalPluginSlots(pluginStore.plugins);
    const panel = resolveSlot('session.rightPanel').find((item) => item.id === 'demo-panel.inspector');
    expect(panel).toMatchObject({
      pluginId: 'demo-panel',
      title: 'Demo Inspector',
      externalPluginId: 'demo-panel',
      entry: 'ui/panel.mjs',
      css: 'ui/panel.css',
      defaultWidth: '50%',
      mobile: 'tab'
    });
    const children = createRawSnippet(() => ({ render: () => '<p>main session</p>' }));
    const onaddcontext = (pluginId: string, chip: { id: string; label: string; content: string }) =>
      addComposerContext(pluginId, chip);
    const onremovecontext = (pluginId: string, id: string) => removeComposerContext(pluginId, id);
    const onreload = vi.fn(() => {
      pluginStore.plugins = [demoPlugin({ generation: 4 })];
    });
    const paneProps = {
      open: true,
      panels: panel ? [panel] : [],
      activeId: panel?.id ?? null,
      sessionId: 's1',
      projectId: null,
      onaddcontext,
      onremovecontext,
      onreload,
      children
    };
    const view = render(SessionSplitPane, paneProps);
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.querySelector('wick-panel')).toBeTruthy();
    });
    const host = view.container.querySelector('.plugin-host') as HTMLElement;
    const shadow = host.shadowRoot as ShadowRoot;
    expect(shadow.mode).toBe('open');
    expect(shadow.adoptedStyleSheets).toHaveLength(1);
    expect(shadow.querySelector('wick-input')).toBeTruthy();
    expect(shadow.querySelector('wick-button')).toBeTruthy();
    const input = shadow.querySelector('wick-input') as HTMLElement & { value: string };
    input.value = 'Selected hero';
    await fireEvent.click(shadow.querySelector('wick-button') as HTMLElement);
    expect(composerContextChips()).toEqual([
      {
        pluginId: 'demo-panel',
        id: 'demo-panel.selection',
        label: 'Demo selection',
        content: 'Selected hero'
      }
    ]);
    const chips: ComposerContextChip[] = composerContextChips();
    const onsubmit = vi.fn();
    const composerProps = {
      sessionId: 's1',
      contextChips: chips,
      onRemoveContextChip: onremovecontext,
      onsubmit,
      oncancel: vi.fn()
    };
    const composer = render(Composer, composerProps);
    expect(screen.getByText('Demo selection')).toBeTruthy();
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'hello from session' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onsubmit).toHaveBeenCalledTimes(1));
    expect(onsubmit).toHaveBeenCalledWith(
      '<plugin-context plugin="demo-panel" label="Demo selection">\nSelected hero\n</plugin-context>\n\nhello from session',
      []
    );
    pluginStore.plugins = [demoPlugin({ generation: 2 })];
    await waitFor(() =>
      expect(runtimeMocks.importer).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.mjs?v=2')
    );
    await waitFor(() => {
      const nextHost = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(nextHost?.shadowRoot?.textContent).toContain('reloaded v2');
    });
    expect(unmountCount).toBeGreaterThanOrEqual(1);
    mode = 'throw';
    pluginStore.plugins = [demoPlugin({ generation: 3 })];
    await waitFor(() => expect(view.container.querySelector('wick-empty-state')).toBeTruthy());
    const empty = view.container.querySelector('wick-empty-state') as HTMLElement;
    expect(empty.getAttribute('title')).toBe('Plugin failed to load');
    expect(empty.getAttribute('description')).toContain('Demo panel failed on v3');
    expect(view.container.querySelector('.plugin-host')).toBeNull();
    mode = 'panel';
    const reloadButton = empty.querySelector('wick-button') as HTMLElement;
    await fireEvent.click(reloadButton);
    expect(onreload).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      const nextHost = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(nextHost?.shadowRoot?.querySelector('wick-panel')).toBeTruthy();
    });
    pluginStore.plugins = [demoPlugin({ enabled: false, generation: 4 })];
    syncExternalPluginSlots(pluginStore.plugins);
    expect(resolveSlot('session.rightPanel').some((item) => item.pluginId === 'demo-panel')).toBe(false);
    await view.rerender({ ...paneProps, panels: resolveSlot('session.rightPanel') });
    expect(screen.queryByTestId('right-panel')).toBeNull();
    clearPluginComposerContext('demo-panel');
    await composer.rerender({ ...composerProps, contextChips: composerContextChips() });
    expect(screen.queryByText('Demo selection')).toBeNull();
    expect(composerContextChips()).toEqual([]);
  });
});
