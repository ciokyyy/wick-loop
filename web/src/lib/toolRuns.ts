import type { FeedItem } from './feed';

export interface TurnFile {
  path: string;
  status: string;
  added: number;
  removed: number;
}

export interface ToolRun {
  name: string;
  input: string;
  output: string;
  status: 'running' | 'completed' | 'failed';
  elapsedMs: number;
  display?: Record<string, unknown>;
  thinking?: boolean;
  live?: boolean;
  startedAt?: number;
  target?: string;
  children?: ToolRun[];
  files?: TurnFile[];
}

type Segment =
  | { type: 'item'; item: FeedItem }
  | { type: 'tools'; id: string; runs: ToolRun[]; running: boolean };

function displayChildrenOf(display?: Record<string, unknown>): ToolRun[] | undefined {
  const raw = display?.children;
  if (!Array.isArray(raw) || raw.length === 0) return undefined;
  return raw
    .filter((c): c is Record<string, unknown> => Boolean(c && typeof c === 'object'))
    .map((c) => {
      const target = typeof c.target === 'string' ? c.target : '';
      const files = Array.isArray(c.files)
        ? c.files
            .filter((f): f is Record<string, unknown> => Boolean(f && typeof f === 'object'))
            .map((f) => ({
              path: typeof f.path === 'string' ? f.path : '',
              status: typeof f.status === 'string' ? f.status : 'M',
              added: typeof f.added === 'number' ? f.added : 0,
              removed: typeof f.removed === 'number' ? f.removed : 0
            }))
            .filter((f) => f.path)
        : [];
      return {
        name: typeof c.name === 'string' ? c.name : 'tool',
        input: typeof c.input === 'string' ? c.input : target ? JSON.stringify({ target, path: target, command: target, pattern: target, query: target }) : '',
        output: typeof c.output === 'string' ? c.output : '',
        status: c.status === 'failed' ? 'failed' : 'completed',
        elapsedMs: typeof c.ms === 'number' ? c.ms : typeof c.elapsedMs === 'number' ? c.elapsedMs : 0,
        target,
        display: c.display && typeof c.display === 'object' ? (c.display as Record<string, unknown>) : undefined,
        ...(files.length ? { files } : {})
      };
    });
}

export function turnFilesFor(items: FeedItem[], assistantId: string, turnEnded = true): TurnFile[] {
  const index = items.findIndex((item) => item.id === assistantId);
  if (index < 0) return [];
  let hasLaterUser = false;
  for (let i = index + 1; i < items.length; i += 1) {
    if (items[i]?.kind === 'user') {
      hasLaterUser = true;
      break;
    }
    if (items[i]?.kind === 'assistant') return [];
  }
  if (!turnEnded && !hasLaterUser) return [];
  const files = new Map<string, TurnFile>();
  for (let i = index - 1; i >= 0; i -= 1) {
    const item = items[i];
    if (!item || item.kind === 'user') break;
    if (item.kind !== 'tool') continue;
    for (const child of runOf(item).children ?? []) {
      for (const file of child.files ?? []) {
        const existing = files.get(file.path);
        files.set(
          file.path,
          existing
            ? {
                path: file.path,
                status: file.status,
                added: existing.added + file.added,
                removed: existing.removed + file.removed
              }
            : { ...file }
        );
      }
    }
  }
  return [...files.values()];
}
export function runOf(item: FeedItem): ToolRun {
  if (item.kind === 'thinking') {
    return {
      name: 'thinking',
      input: '',
      output: item.text ?? '',
      status: item.live ? 'running' : 'completed',
      elapsedMs: item.elapsedMs ?? 0,
      thinking: true,
      startedAt: item.startedAt,
      live: item.live,
    };
  }
  const children = displayChildrenOf(item.display);
  return {
    name: item.tool || item.name || '',
    input: item.input ?? '',
    output: item.output ?? item.body ?? '',
    status: item.status ?? (item.finished ? 'completed' : 'running'),
    elapsedMs: item.elapsedMs ?? 0,
    startedAt: item.startedAt,
    display: item.display,
    ...(children ? { children } : {}),
  };
}

export function segments(items: FeedItem[]): Segment[] {
  const out: Segment[] = [];
  for (const item of items) {
    if (item.kind !== 'tool' && item.kind !== 'thinking') {
      out.push({ type: 'item', item });
      continue;
    }
    const last = out.at(-1);
    const run = runOf(item);
    if (last?.type === 'tools') {
      last.runs.push(run);
      last.running ||= run.status === 'running' || !!item.live;
    } else {
      out.push({ type: 'tools', id: item.id, runs: [run], running: run.status === 'running' || !!item.live });
    }
  }
  return out;
}
