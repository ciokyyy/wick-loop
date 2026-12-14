import { describe, expect, it } from 'vitest';
import type { FeedItem } from './feed';
import { findHits, promptTurns } from './sessionFind';

const items = [
  { id: 'p1', kind: 'user', text: 'Build the find bar' },
  { id: 't1', kind: 'tool', tool: 'read', input: '{"path":"Feed.svelte"}', status: 'completed' },
  { id: 'a1', kind: 'assistant', text: 'The navigator jumps between prompts.' },
  { id: 's1', kind: 'steer', text: 'Also polish the layout', route: 'injected' },
  { id: 'q1', kind: 'steer', text: 'queued words', route: 'pending' },
  { id: 'n1', kind: 'notice', text: 'Compacted 12 turns' }
] as FeedItem[];

describe('promptTurns', () => {
  it('numbers delivered user prompts and steers in order', () => {
    const turns = promptTurns(items);
    expect(turns.map((turn) => turn.id)).toEqual(['p1', 's1']);
    expect(turns.map((turn) => turn.label)).toEqual(['Prompt 1', 'Prompt 2']);
    expect(turns[0].snippet).toBe('Build the find bar');
  });
});

describe('findHits', () => {
  it('falls back to the prompt turns for an empty query', () => {
    expect(findHits(items, '   ').map((hit) => hit.id)).toEqual(['p1', 's1']);
  });

  it('matches message text case-insensitively', () => {
    expect(findHits(items, 'NAVIGATOR').map((hit) => hit.id)).toEqual(['a1']);
    expect(findHits(items, 'navigator')[0].label).toBe('Assistant');
  });

  it('matches a tool title and its input once per work fold', () => {
    expect(findHits(items, 'read').map((hit) => hit.id)).toEqual(['t1']);
    expect(findHits(items, 'feed.svelte').map((hit) => hit.id)).toEqual(['t1']);
    expect(findHits(items, 'read')[0].label).toBe('Tool \u00b7 read');
  });

  it('shows a JSON tool input as readable text', () => {
    const tool = {
      id: 't2',
      kind: 'tool',
      tool: 'execute',
      input: JSON.stringify({ arguments: { code: 'grep -rn worker src' } }),
      status: 'completed'
    } as FeedItem;
    const [hit] = findHits([tool], 'worker');
    expect(hit.snippet).toBe('grep -rn worker src');
  });

  it('labels prompts, context rows and notices', () => {
    expect(findHits(items, 'find bar')[0].label).toBe('Prompt 1');
    expect(findHits(items, 'compacted')[0].label).toBe('Notice');
    expect(findHits(items, 'polish the layout')[0].label).toBe('Steer');
  });

  it('clips a long snippet around the match', () => {
    const long = { id: 'a2', kind: 'assistant', text: 'x'.repeat(400) + ' needle ' + 'y'.repeat(400) } as FeedItem;
    const [hit] = findHits([long], 'needle');
    expect(hit.snippet).toContain('needle');
    expect(hit.snippet.length).toBeLessThanOrEqual(140);
    expect(hit.snippet.startsWith('\u2026')).toBe(true);
  });

  it('ignores a queued steer that is not in the feed yet', () => {
    expect(findHits(items, 'queued').map((hit) => hit.id)).toEqual([]);
  });
});
