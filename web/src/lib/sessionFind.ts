import type { FeedItem } from './feed';
import { segments } from './toolRuns';

export type FindHit = {
  id: string;
  kind: 'prompt' | 'steer' | 'message' | 'tool' | 'notice';
  label: string;
  snippet: string;
};

const CLIP = 140;

const squash = (text: string) => text.replace(/\s+/g, ' ').trim();

const clip = (text: string, max = CLIP) => {
  const clean = squash(text);
  return clean.length > max ? `${clean.slice(0, max - 1)}\u2026` : clean;
};

function readable(input: string): string {
  const walk = (value: unknown): string[] =>
    typeof value === 'string'
      ? [value]
      : Array.isArray(value)
        ? value.flatMap(walk)
        : value && typeof value === 'object'
          ? Object.values(value).flatMap(walk)
          : [];
  try {
    return walk(JSON.parse(input)).join(' ');
  } catch {
    return input;
  }
}

function snippetOf(text: string, needle: string): string {
  const clean = squash(text);
  const found = clean.toLowerCase().indexOf(needle);
  if (found < 0) return clip(clean);
  const start = Math.max(0, found - 32);
  const head = start > 0 ? '\u2026' : '';
  const tail = start + CLIP < clean.length ? '\u2026' : '';
  return `${head}${clean.slice(start, start + CLIP - head.length - tail.length)}${tail}`;
}

const inFeed = (item: FeedItem) => item.route !== 'pending';

export function promptTurns(items: FeedItem[]): FindHit[] {
  const turns: FindHit[] = [];
  for (const item of items) {
    if (!inFeed(item) || item.report) continue;
    if (item.kind !== 'user' && item.kind !== 'steer') continue;
    turns.push({
      id: item.id,
      kind: item.kind === 'steer' ? 'steer' : 'prompt',
      label: `Prompt ${turns.length + 1}`,
      snippet: clip(item.text ?? '') || '(no text)'
    });
  }
  return turns;
}

function labelOf(item: FeedItem): { kind: FindHit['kind']; label: string } {
  if (item.kind === 'user') return { kind: 'prompt', label: 'Prompt' };
  if (item.kind === 'steer') return { kind: 'steer', label: 'Steer' };
  if (item.kind === 'compression') return { kind: 'notice', label: 'Context' };
  if (item.kind === 'error') return { kind: 'notice', label: 'Error' };
  if (item.kind === 'notice') return { kind: 'notice', label: 'Notice' };
  return { kind: 'message', label: 'Assistant' };
}

export function findHits(items: FeedItem[], query: string): FindHit[] {
  const needle = squash(query).toLowerCase();
  if (!needle) return promptTurns(items);
  const hits: FindHit[] = [];
  let turn = 0;
  for (const seg of segments(items.filter(inFeed))) {
    if (seg.type === 'tools') {
      const run = seg.runs.find((entry) =>
        `${entry.thinking ? 'thinking' : entry.name} ${entry.target ?? ''} ${readable(entry.input)}`
          .toLowerCase()
          .includes(needle)
      );
      if (run) {
        const title = run.thinking ? 'thinking' : run.name || 'tool';
        hits.push({
          id: seg.id,
          kind: 'tool',
          label: `Tool \u00b7 ${title}`,
          snippet: snippetOf(`${run.target ?? ''} ${readable(run.input)}`, needle) || title
        });
      }
      continue;
    }
    const item = seg.item;
    if ((item.kind === 'user' || item.kind === 'steer') && !item.report) turn += 1;
    const text = item.text ?? item.body ?? '';
    if (!text.toLowerCase().includes(needle)) continue;
    const named = labelOf(item);
    hits.push({
      id: item.id,
      kind: named.kind,
      label: named.kind === 'prompt' ? `Prompt ${turn}` : named.label,
      snippet: snippetOf(text, needle)
    });
  }
  return hits;
}
