import { describe, expect, it } from 'vitest';
import type { FeedItem } from './feed';
import { runOf, segments, turnFilesFor } from './toolRuns';

const tool = (id: string, extra: Partial<FeedItem> = {}): FeedItem => ({
  id,
  kind: 'tool',
  tool: 'read',
  name: 'mcp__wick__read',
  input: '{"path":"a.rs"}',
  output: 'x',
  status: 'completed',
  finished: true,
  ...extra
});

describe('segments', () => {
  it('folds consecutive tools and thinking into one block between messages', () => {
    const items: FeedItem[] = [
      { id: 'u', kind: 'user', text: 'go' },
      { id: 'th', kind: 'thinking', text: 'hmm' },
      tool('t1'),
      tool('t2', { status: 'running', finished: false }),
      { id: 'a', kind: 'assistant', text: 'done' },
      tool('t3')
    ];
    const out = segments(items);
    expect(out.map((s) => s.type)).toEqual(['item', 'tools', 'item', 'tools']);
    const block = out[1];
    expect(block.type === 'tools' && block.runs.map((r) => r.name)).toEqual(['thinking', 'read', 'read']);
    expect(block.type === 'tools' && block.running).toBe(true);
  });

  it('maps a tool item to a run and marks thinking', () => {
    expect(runOf(tool('t', { elapsedMs: 1200 }))).toMatchObject({ name: 'read', elapsedMs: 1200, status: 'completed' });
    expect(runOf({ id: 'x', kind: 'thinking', text: 'why' })).toMatchObject({ thinking: true, output: 'why' });
  });

  it('returns modified files from execute children for the final assistant message of a turn only', () => {
    const items: FeedItem[] = [
      { id: 'u', kind: 'user', text: 'go' },
      tool('t1', {
        tool: 'execute',
        display: { children: [{ name: 'edit', target: 'a.ts', ms: 5, status: 'completed', files: [{ path: 'a.ts', status: 'M', added: 3, removed: 1 }] }] }
      }),
      tool('t2', {
        tool: 'execute',
        display: { children: [{ name: 'write', target: 'a.ts', ms: 5, status: 'completed', files: [{ path: 'a.ts', status: 'M', added: 2, removed: 0 }] }, { name: 'write', target: 'b.ts', ms: 5, status: 'completed', files: [{ path: 'b.ts', status: 'A', added: 4, removed: 0 }] }] }
      }),
      { id: 'mid', kind: 'assistant', text: 'working' },
      { id: 'final', kind: 'assistant', text: 'done' },
      { id: 'u2', kind: 'user', text: 'next' },
      tool('t3', {
        tool: 'execute',
        display: { children: [{ name: 'edit', target: 'c.ts', ms: 5, status: 'completed', files: [{ path: 'c.ts', status: 'M', added: 1, removed: 0 }] }] }
      }),
      { id: 'final2', kind: 'assistant', text: 'next done' }
    ];
    expect(turnFilesFor(items, 'mid')).toEqual([]);
    expect(turnFilesFor(items, 'final')).toEqual([
      { path: 'a.ts', status: 'M', added: 5, removed: 1 },
      { path: 'b.ts', status: 'A', added: 4, removed: 0 }
    ]);
    expect(turnFilesFor(items, 'final2')).toEqual([{ path: 'c.ts', status: 'M', added: 1, removed: 0 }]);
  });

  it('suppresses working-turn files unless a later user message ended the turn', () => {
    const items: FeedItem[] = [
      { id: 'u', kind: 'user', text: 'go' },
      tool('t1', {
        tool: 'execute',
        display: { children: [{ name: 'edit', target: 'a.ts', ms: 5, status: 'completed', files: [{ path: 'a.ts', status: 'M', added: 3, removed: 1 }] }] }
      }),
      { id: 'mid', kind: 'assistant', text: 'working' }
    ];
    const files = [{ path: 'a.ts', status: 'M', added: 3, removed: 1 }];
    expect(turnFilesFor(items, 'mid', false)).toEqual([]);
    expect(turnFilesFor(items, 'mid')).toEqual(files);
    const withLaterTool = [...items, tool('t2')];
    expect(turnFilesFor(withLaterTool, 'mid', false)).toEqual([]);
    expect(turnFilesFor([...items, { id: 'u2', kind: 'user', text: 'next' }], 'mid', false)).toEqual(files);
  });
});
