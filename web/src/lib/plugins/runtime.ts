import { createHostApi, scopedExtPath, type HostApi, type HostApiExtras, type HostApiSession, type HostApiTheme } from './hostApi';
import { createHostApiBlocks } from './blocks';
import { applyWickStyles } from '$lib/design-system/styles';

export interface PluginModule {
  mount(shadowRoot: ShadowRoot, hostApi: HostApi): (() => void) | void;
}

export type { HostApiExtras } from './hostApi';

type PluginFetcher = (url: string) => Promise<Response>;

interface RuntimeDeps {
  importer?: (url: string) => Promise<PluginModule>;
  fetcher?: PluginFetcher;
}

interface MountExternalPluginOptions {
  pluginId: string;
  entry: string;
  css?: string | null;
  generation: number;
  hostApiOptions?: HostApiExtras;
  signal?: AbortSignal;
}

export interface MountedPluginHandle {
  shadowRoot: ShadowRoot;
  hostApi: HostApi;
  unmount(): void;
}

const owners = new WeakMap<Element, symbol>();

export function normalizePluginAssetUrl(pluginId: string, relPath: string, generation: number): string {
  if (!relPath) {
    throw new Error('Plugin asset path is required');
  }
  return `${scopedExtPath(pluginId, relPath)}?v=${generation}`;
}

export async function loadPluginCss(
  url: string,
  fetcher: PluginFetcher = (input) => globalThis.fetch(input)
): Promise<CSSStyleSheet> {
  const response = await fetcher(url);
  if (!response.ok) {
    throw new Error(`Failed to load plugin stylesheet ${url}: ${response.status}`);
  }
  const sheet = new CSSStyleSheet();
  sheet.replaceSync((await response.text()) ?? '');
  return sheet;
}

function abortError(): Error {
  if (typeof DOMException !== 'undefined') {
    return new DOMException('Plugin load aborted', 'AbortError');
  }
  const error = new Error('Plugin load aborted');
  error.name = 'AbortError';
  return error;
}

function throwIfAborted(signal?: AbortSignal): void {
  if (signal?.aborted) throw abortError();
}

function withAbort<T>(promise: Promise<T>, signal?: AbortSignal): Promise<T> {
  if (!signal) return promise;
  if (signal.aborted) return Promise.reject(abortError());
  return new Promise<T>((resolve, reject) => {
    const onAbort = () => reject(abortError());
    signal.addEventListener('abort', onAbort, { once: true });
    promise.then(
      (value) => {
        signal.removeEventListener('abort', onAbort);
        resolve(value);
      },
      (cause) => {
        signal.removeEventListener('abort', onAbort);
        reject(cause);
      }
    );
  });
}

function defaultImporter(url: string): Promise<PluginModule> {
  return import(/* @vite-ignore */ url) as Promise<PluginModule>;
}

function trackSubscription<T>(
  register: (fn: (value: T) => void) => () => void,
  fn: (value: T) => void,
  cleanups: Set<() => void>
): () => void {
  const raw = register(fn);
  const stop = () => {
    cleanups.delete(stop);
    raw();
  };
  cleanups.add(stop);
  return stop;
}

function wrapHostApi(api: HostApi, cleanups: Set<() => void>, extras: HostApiExtras = {}): HostApi {
  const session: HostApiSession = {
    get id() {
      return api.session.id;
    },
    get projectId() {
      return api.session.projectId;
    },
    subscribe: (fn) => trackSubscription((listener) => api.session.subscribe(listener), fn, cleanups)
  };
  const theme: HostApiTheme = {
    current: () => api.theme.current(),
    subscribe: (fn) => trackSubscription((listener) => api.theme.subscribe(listener), fn, cleanups)
  };
  const blocks = createHostApiBlocks({
    pluginId: api.pluginId,
    appProjectId: extras.appProjectId,
    navigate: extras.navigate,
    cleanups
  });
  return { ...api, session, theme, blocks };
}

function clearOwnedRoot(hostEl: Element, shadowRoot: ShadowRoot, token: symbol): void {
  if (owners.get(hostEl) !== token) return;
  owners.delete(hostEl);
  shadowRoot.replaceChildren();
  shadowRoot.adoptedStyleSheets = [];
}

function disposeHandle(
  hostEl: Element,
  shadowRoot: ShadowRoot,
  token: symbol,
  pluginId: string,
  registry: { pluginUnmount?: () => void; cleanups: Set<() => void>; unmounted: boolean }
): void {
  if (registry.unmounted) return;
  registry.unmounted = true;
  if (registry.pluginUnmount) {
    const fn = registry.pluginUnmount;
    registry.pluginUnmount = undefined;
    try {
      fn();
    } catch (cause) {
      console.warn(`Plugin ${pluginId} unmount failed`, cause);
    }
  }
  for (const cleanup of Array.from(registry.cleanups)) {
    cleanup();
  }
  registry.cleanups.clear();
  clearOwnedRoot(hostEl, shadowRoot, token);
}

export async function mountExternalPlugin(
  hostEl: Element,
  opts: MountExternalPluginOptions,
  deps: RuntimeDeps = {}
): Promise<MountedPluginHandle> {
  const { signal } = opts;
  throwIfAborted(signal);
  const entryUrl = normalizePluginAssetUrl(opts.pluginId, opts.entry, opts.generation);
  const cssUrl = opts.css ? normalizePluginAssetUrl(opts.pluginId, opts.css, opts.generation) : null;
  const importer = deps.importer ?? defaultImporter;
  const fetcher = deps.fetcher ?? ((url: string) => globalThis.fetch(url));
  const modPromise = Promise.resolve().then(() => importer(entryUrl));
  const cssPromise = cssUrl ? loadPluginCss(cssUrl, fetcher) : Promise.resolve<CSSStyleSheet | null>(null);
  const [mod, sheet] = await withAbort(Promise.all([modPromise, cssPromise]), signal);
  throwIfAborted(signal);
  if (typeof mod?.mount !== 'function') {
    throw new Error(`Plugin ${opts.pluginId} does not export a mount function`);
  }
  const shadowRoot = hostEl.shadowRoot ?? hostEl.attachShadow({ mode: 'open' });
  const token = Symbol(opts.pluginId);
  owners.set(hostEl, token);
  shadowRoot.replaceChildren();
  try {
    shadowRoot.adoptedStyleSheets = sheet ? [sheet] : [];
  } catch {}
  applyWickStyles(shadowRoot);
  const cleanups = new Set<() => void>();
  const baseApi = createHostApi({ ...(opts.hostApiOptions ?? {}), pluginId: opts.pluginId });
  const hostApi = wrapHostApi(baseApi, cleanups, opts.hostApiOptions ?? {});
  const registry: { pluginUnmount?: () => void; cleanups: Set<() => void>; unmounted: boolean } = {
    cleanups,
    unmounted: false
  };
  try {
    const result = mod.mount(shadowRoot, hostApi);
    if (typeof result !== 'function' && result != null) {
      throw new Error(`Plugin ${opts.pluginId} mount must return an unmount function or void`);
    }
    registry.pluginUnmount = result ?? undefined;
  } catch (cause) {
    disposeHandle(hostEl, shadowRoot, token, opts.pluginId, registry);
    throw cause;
  }
  return {
    shadowRoot,
    hostApi,
    unmount: () => disposeHandle(hostEl, shadowRoot, token, opts.pluginId, registry)
  };
}
