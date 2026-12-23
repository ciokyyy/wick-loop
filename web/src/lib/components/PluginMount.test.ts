import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { registerWickDesignSystem } from '$lib/design-system';
import { pluginStore } from '$lib/plugins/store.svelte';
import PluginMount from './PluginMount.svelte';
import type { PluginModule } from '$lib/plugins/runtime';

const mocks = vi.hoisted(() => ({
  importer: vi.fn(),
  fetcher: vi.fn()
}));

vi.mock('$lib/plugins/runtime', async (importOriginal) => {
  const actual = await importOriginal<typeof import('$lib/plugins/runtime')>();
  return {
    ...actual,
    mountExternalPlugin: (
      hostEl: Element,
      opts: Parameters<typeof actual.mountExternalPlugin>[1],
      deps?: Parameters<typeof actual.mountExternalPlugin>[2]
    ) => actual.mountExternalPlugin(hostEl, opts, {
      ...(deps ?? {}),
      importer: mocks.importer as unknown as (url: string) => Promise<PluginModule>,
      fetcher: mocks.fetcher as unknown as (url: string) => Promise<Response>
    })
  };
});

function mockResponse(body: string) {
  return { ok: true, status: 200, text: async () => body } as Response;
}

function baseProps(overrides: Record<string, unknown> = {}) {
  return {
    pluginId: 'demo-panel',
    entry: 'ui/panel.mjs',
    css: 'ui/panel.css',
    generation: 1,
    hostApiOptions: {},
    onReload: vi.fn(),
    ...overrides
  };
}

beforeAll(() => {
  registerWickDesignSystem();
});

afterEach(() => {
  vi.restoreAllMocks();
  mocks.importer.mockReset();
  mocks.fetcher.mockReset();
  pluginStore.plugins = [];
  pluginStore.loaded = false;
  document.body.innerHTML = '';
});

describe('PluginMount', () => {
  it('mounts plugin code into an open ShadowRoot with adopted CSS', async () => {
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockResolvedValue({
      mount(root: ShadowRoot, api: { apiBase: string }) {
        expect(api.apiBase).toBe('/ext/demo-panel');
        root.innerHTML = '<span data-testid="mounted">mounted</span>';
        return vi.fn();
      }
    } as PluginModule);
    const view = render(PluginMount, { props: baseProps() });
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toContain('mounted');
    });
    const host = view.container.querySelector('.plugin-host') as HTMLElement;
    expect(host.shadowRoot?.mode).toBe('open');
    expect(host.shadowRoot?.adoptedStyleSheets).toHaveLength(3);
    expect(mocks.importer).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.mjs?v=1');
  });

  it('renders a sibling error boundary on mount failure and reloads on button click', async () => {
    const onReload = vi.fn();
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockResolvedValueOnce({
      mount() {
        throw new Error('boom exploded');
      }
    } as PluginModule);
    const view = render(PluginMount, { props: baseProps({ onReload }) });
    await waitFor(() => {
      expect(view.container.querySelector('wick-empty-state')).toBeTruthy();
    });
    const empty = view.container.querySelector('wick-empty-state') as HTMLElement;
    expect(empty.getAttribute('title')).toBe('Plugin failed to load');
    expect(empty.getAttribute('description')).toContain('boom exploded');
    expect(empty.closest('.plugin-host')).toBeNull();
    expect(view.container.querySelector('.plugin-host')).toBeNull();
    const reload = view.container.querySelector('wick-button') as HTMLElement;
    expect(reload.textContent).toContain('Reload plugin');
    mocks.importer.mockResolvedValueOnce({
      mount(root: ShadowRoot) {
        root.textContent = 'recovered';
        return vi.fn();
      }
    } as PluginModule);
    await fireEvent.click(reload);
    expect(onReload).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toContain('recovered');
    });
    expect(view.container.querySelector('wick-empty-state')).toBeNull();
  });

  it('unmounts v1 and mounts v2 with a new generation query on generation bump', async () => {
    const unmounts: Record<string, ReturnType<typeof vi.fn>> = {};
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockImplementation(async (url: string) => {
      const version = url.includes('?v=2') ? 'v2' : 'v1';
      const unmount = vi.fn();
      unmounts[version] = unmount;
      return {
        mount(root: ShadowRoot) {
          root.innerHTML = `<span>${version}</span>`;
          return unmount;
        }
      } as PluginModule;
    });
    const view = render(PluginMount, { props: baseProps({ generation: 1 }) });
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toBe('v1');
    });
    await view.rerender(baseProps({ generation: 2 }));
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toBe('v2');
    });
    expect(unmounts.v1).toHaveBeenCalledTimes(1);
    expect(mocks.importer).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.mjs?v=1');
    expect(mocks.importer).toHaveBeenCalledWith('/ext/demo-panel/ui/panel.mjs?v=2');
  });

  it('recovers from a failed mount when generation increments', async () => {
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockResolvedValueOnce({
      mount() {
        throw new Error('v1 failed');
      }
    } as PluginModule);
    const view = render(PluginMount, { props: baseProps({ generation: 1 }) });
    await waitFor(() => expect(view.container.querySelector('wick-empty-state')).toBeTruthy());
    mocks.importer.mockResolvedValueOnce({
      mount(root: ShadowRoot) {
        root.textContent = 'recovered v2';
        return vi.fn();
      }
    } as PluginModule);
    await view.rerender(baseProps({ generation: 2 }));
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toBe('recovered v2');
    });
    expect(view.container.querySelector('wick-empty-state')).toBeNull();
    expect(mocks.importer).toHaveBeenLastCalledWith('/ext/demo-panel/ui/panel.mjs?v=2');
  });

  it('unmounts plugin when the component is destroyed', async () => {
    const pluginUnmount = vi.fn();
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockResolvedValue({
      mount(root: ShadowRoot) {
        root.textContent = 'alive';
        return pluginUnmount;
      }
    } as PluginModule);
    const view = render(PluginMount, { props: baseProps() });
    await waitFor(() => {
      const host = view.container.querySelector('.plugin-host') as HTMLElement | null;
      expect(host?.shadowRoot?.textContent).toBe('alive');
    });
    view.unmount();
    expect(pluginUnmount).toHaveBeenCalledTimes(1);
  });
  it('signals readiness after mount and cleanup on unmount', async () => {
    const onReady = vi.fn();
    const onUnready = vi.fn();
    mocks.fetcher.mockResolvedValue(mockResponse(':host { color: red; }'));
    mocks.importer.mockResolvedValue({
      mount(root: ShadowRoot) {
        root.textContent = 'ready';
        return vi.fn();
      }
    } as PluginModule);
    const view = render(PluginMount, { props: baseProps({ onReady, onUnready }) });
    await waitFor(() => expect(onReady).toHaveBeenCalledTimes(1));
    expect(onUnready).not.toHaveBeenCalled();
    view.unmount();
    expect(onUnready).toHaveBeenCalledTimes(1);
  });
});
