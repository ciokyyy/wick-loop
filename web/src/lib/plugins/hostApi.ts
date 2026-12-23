export type BlockKind = 'sessionList' | 'sessionView' | 'feed' | 'composer' | 'newSessionButton';

export interface HostApiBlocks {
  mount(target: Element, kind: BlockKind, props?: Record<string, unknown>): () => void;
}

export interface ComposerContextChip {
  pluginId: string;
  id: string;
  label: string;
  content: string;
  truncated?: boolean;
}

export type ComposerContextInput = Pick<ComposerContextChip, 'id' | 'label' | 'content'>;

function escapeAttribute(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/"/g, '&quot;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

export function formatPluginContextPrefix(chips: ComposerContextChip[]): string {
  if (chips.length === 0) return '';
  const blocks = chips.map(
    (chip) =>
      `<plugin-context plugin="${escapeAttribute(chip.pluginId)}" label="${escapeAttribute(chip.label)}">\n${chip.content}\n</plugin-context>`
  );
  return `${blocks.join('\n')}\n\n`;
}
type PluginTheme = 'dark' | 'light';

interface PluginSessionInfo {
  id: string | null;
  projectId: string | null;
}

export interface HostApiSession extends PluginSessionInfo {
  subscribe(fn: (session: PluginSessionInfo) => void): () => void;
}

export interface HostApiTheme {
  current(): PluginTheme;
  subscribe(fn: (theme: PluginTheme) => void): () => void;
}

interface HostApiComposer {
  addContext(chip: ComposerContextInput): void;
  removeContext(id: string): void;
}

interface HostApiState {
  get<T>(): T | null;
  set<T>(value: T): void;
}

interface HostApiPanel {
  close(): void;
}

export interface HostApi {
  pluginId: string;
  apiBase: string;
  wsUrl(path: string): string;
  fetch(path: string, init?: RequestInit): Promise<Response>;
  session: HostApiSession;
  theme: HostApiTheme;
  composer: HostApiComposer;
  state: HostApiState;
  panel: HostApiPanel;
  blocks?: HostApiBlocks;
}

export interface HostApiExtras {
  session?: PluginSessionInfo;
  subscribeSession?: (fn: (session: PluginSessionInfo) => void) => () => void;
  composer?: Partial<HostApiComposer>;
  panel?: Partial<HostApiPanel>;
  appProjectId?: string | null;
  navigate?: (path: string) => void | Promise<void>;
}

interface HostApiOptions extends HostApiExtras {
  pluginId: string;
}

const noop = () => {};

export function scopedExtPath(pluginId: string, rawPath: string): string {
  const raw = String(rawPath ?? '');
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) || raw.startsWith('//') || raw.includes('\\')) {
    throw new Error('Plugin path must stay under /ext scope');
  }
  const clean = raw.replace(/^\/+/, '');
  const pathPart = clean.split(/[?#]/, 1)[0];
  let decoded = pathPart;
  try {
    decoded = decodeURIComponent(pathPart);
  } catch {
    decoded = pathPart;
  }
  if (decoded.split('/').some((segment) => segment === '..')) {
    throw new Error('Plugin path traversal is not allowed');
  }
  return `/ext/${pluginId}/${clean}`;
}

function makeSession(opts: HostApiOptions): HostApiSession {
  const current = (): PluginSessionInfo => ({
    id: opts.session?.id ?? null,
    projectId: opts.session?.projectId ?? null
  });
  return {
    get id() {
      return current().id;
    },
    get projectId() {
      return current().projectId;
    },
    subscribe(fn) {
      fn(current());
      if (!opts.subscribeSession) return noop;
      return opts.subscribeSession(fn) ?? noop;
    }
  };
}

function makeTheme(): HostApiTheme {
  const current = (): PluginTheme => {
    const root = typeof document === 'undefined' ? null : document.documentElement;
    return root?.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
  };
  return {
    current,
    subscribe(fn) {
      fn(current());
      if (typeof MutationObserver === 'undefined' || typeof document === 'undefined') return noop;
      const observer = new MutationObserver(() => fn(current()));
      observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
      return () => observer.disconnect();
    }
  };
}

function makeState(pluginId: string): HostApiState {
  const key = `wick:plugin-state:${pluginId}`;
  return {
    get<T>(): T | null {
      if (typeof sessionStorage === 'undefined') return null;
      try {
        const raw = sessionStorage.getItem(key);
        return raw === null ? null : (JSON.parse(raw) as T);
      } catch {
        return null;
      }
    },
    set<T>(value: T): void {
      if (typeof sessionStorage === 'undefined') return;
      try {
        const raw = JSON.stringify(value);
        if (raw !== undefined) sessionStorage.setItem(key, raw);
      } catch {
        return;
      }
    }
  };
}

function makeComposer(opts: HostApiOptions): HostApiComposer {
  return {
    addContext(chip) {
      opts.composer?.addContext?.(chip);
    },
    removeContext(id) {
      opts.composer?.removeContext?.(id);
    }
  };
}

function makePanel(opts: HostApiOptions): HostApiPanel {
  return {
    close() {
      opts.panel?.close?.();
    }
  };
}

function makeWsUrl(pluginId: string, path: string): string {
  const loc = globalThis.location;
  const proto = loc.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${proto}//${loc.host}${scopedExtPath(pluginId, path)}`;
}

function makeFetch(pluginId: string): HostApi['fetch'] {
  return async (path, init) => globalThis.fetch(scopedExtPath(pluginId, path), init);
}

export function createHostApi(opts: HostApiOptions): HostApi {
  const pluginId = opts.pluginId;
  return {
    pluginId,
    apiBase: `/ext/${pluginId}`,
    wsUrl: (path) => makeWsUrl(pluginId, path),
    fetch: makeFetch(pluginId),
    session: makeSession(opts),
    theme: makeTheme(),
    composer: makeComposer(opts),
    state: makeState(pluginId),
    panel: makePanel(opts)
  };
}
