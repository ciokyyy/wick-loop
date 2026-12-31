import { describe, expect, it } from 'vitest';
import { applyEvent, applySnapshot, emptyFeedState, type FeedState } from './feed';
import type { EventKind, SessionEvent } from './api/types';

const ev = (kind: EventKind, data: Record<string, unknown>, seq = 1): SessionEvent => ({
  v: 1,
  seq,
  sessionId: 's1',
  kind,
  at: 0,
  data
});

const run = (...events: SessionEvent[]): FeedState =>
  events.reduce((state, event) => applyEvent(state, event), emptyFeedState());

describe('feed reducer', () => {
  it('appends assistant chunks into one live row', () => {
    const state = run(ev('assistant_chunk', { text: 'Hel' }), ev('assistant_chunk', { text: 'lo' }, 2));
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({ kind: 'assistant', text: 'Hello', live: true });
  });

  it('closes the live row and records image count on a prompt', () => {
    const state = run(
      ev('assistant_chunk', { text: 'done' }),
      ev('prompt', { text: 'go on', imagesCount: 2 }, 2)
    );
    expect(state.items[0]).toMatchObject({ kind: 'assistant', live: false });
    expect(state.items[1]).toMatchObject({ kind: 'user', text: 'go on', imagesCount: 2 });
  });

  it('names an agy or pi tool without its server prefix and summarises it from its input', () => {
    const state = run(
      ev('tool_started', { id: 't2', name: 'wick_bash', input: { command: 'ls -la' } }),
      ev('tool_finished', { id: 't2', output: 'List directory' }, 2),
      ev('tool_started', { id: 't3', name: 'mcp__wick__read', input: { path: 'src/lib.rs' } }, 3),
      ev('tool_finished', { id: 't3', output: '1  fn main()' }, 4)
    );
    expect(state.items[0]).toMatchObject({ kind: 'tool', tool: 'bash', summary: 'ls -la', finished: true });
    expect(state.items[1]).toMatchObject({ kind: 'tool', tool: 'read', summary: 'src/lib.rs', finished: true });
  });
  it('merges tool_finished into the tool_started row', () => {
    const state = run(
      ev('tool_started', { id: 't1', name: 'read', summary: 'src/a.rs', meta: 'lines 1-4' }),
      ev('tool_finished', { id: 't1', name: 'read', output: '1  a', meta: 'lines 1-4 · 3 ms' }, 2)
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({
      kind: 'tool',
      tool: 'read',
      summary: 'src/a.rs',
      body: '1  a',
      meta: 'lines 1-4 · 3 ms',
      finished: true
    });
  });

  it('creates a tool row when only the finish event arrives', () => {
    const state = run(ev('tool_finished', { name: 'bash', summary: 'cargo test', output: 'ok' }));
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({ kind: 'tool', tool: 'bash', summary: 'cargo test', finished: true });
  });
  it('reads a Claude tool result given as text blocks', () => {
    const state = run(
      ev('tool_started', { id: 'c1', name: 'mcp__wick__bash', input: { command: 'ls' } }),
      ev('tool_finished', { id: 'c1', output: [{ type: 'text', text: 'a.txt' }, { type: 'text', text: 'b.txt' }] }, 2)
    );
    expect(state.items[0]).toMatchObject({ kind: 'tool', tool: 'bash', body: 'a.txt\nb.txt', finished: true });
  });

  it('moves a queued steer to its delivery route', () => {
    const state = run(
      ev('steer_queued', { id: 'q1', text: 'hold on' }),
      ev('steer_delivered', { id: 'q1', route: 'injected' }, 2)
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({ kind: 'steer', text: 'hold on', route: 'injected' });
  });

  it('keeps the image count of a queued steer after delivery', () => {
    const state = run(
      ev('steer_queued', { id: 'q2', text: 'look', imagesCount: 1 }),
      ev('steer_delivered', { id: 'q2', route: 'injected' }, 2)
    );
    expect(state.items[0]).toMatchObject({ kind: 'steer', imagesCount: 1, route: 'injected' });
  });

  it('keeps a delivered steer where it was queued', () => {
    const state = run(
      ev('assistant_chunk', { text: 'first' }, 1),
      ev('steer_queued', { id: 'q3', text: 'hold on' }, 2),
      ev('tool_started', { id: 't1', name: 'wick_bash', input: { command: 'ls' } }, 3),
      ev('tool_finished', { id: 't1', output: 'ok' }, 4),
      ev('steer_delivered', { id: 'q3', route: 'injected' }, 5)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['assistant', 'steer', 'tool']);
  });

  it('keeps a queued steer out of the streaming row', () => {
    const state = run(
      ev('thinking_chunk', { text: 'first ' }, 1),
      ev('steer_queued', { id: 'q4', text: 'hold on' }, 2),
      ev('thinking_chunk', { text: 'second' }, 3),
      ev('tool_started', { id: 't1', name: 'wick_bash', input: { command: 'ls' } }, 4)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['thinking', 'steer', 'tool']);
    expect(state.items[0]).toMatchObject({ kind: 'thinking', text: 'first second', live: false });
  });

  it('carries the prompt-cache counts of the latest request', () => {
    const state = run(
      ev('usage', { inputTokens: 1000, cachedTokens: 600, cacheCreationTokens: 100, contextWindow: 1_000_000 })
    );
    expect(state.usage).toEqual({ used: 1000, window: 1_000_000, cachedTokens: 600, cacheCreationTokens: 100 });
  });

  it('leaves the cache counts out when the provider reports none', () => {
    expect(run(ev('usage', { inputTokens: 1000, contextWindow: 1_000_000 })).usage).toEqual({
      used: 1000,
      window: 1_000_000
    });
  });

  it('tracks status and usage', () => {
    const state = run(
      ev('status', { state: 'working' }),
      ev('usage', { inputTokens: 412_000, contextWindow: 1_000_000 }, 2)
    );
    expect(state.status).toBe('working');
    expect(state.usage).toEqual({ used: 412_000, window: 1_000_000 });
    expect(applyEvent(state, ev('status', { state: 'cancelled' }, 3)).status).toBe('idle');
  });

  it('keeps compression, notice and error rows', () => {
    const state = run(
      ev('compression', { text: 'Compressed 38 turns.' }),
      ev('notice', { id: 'n1', text: 'bg1 exited', route: 'idle' }, 2),
      ev('error', { message: 'daemon lost' }, 3)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['compression', 'notice', 'error']);
    expect(state.items[2].text).toBe('daemon lost');
  });
  it('shows an old skill-review notice as a plain compression row', () => {
    const state = run(
      ev('compression', {
        action: 'skill-review',
        text: 'skill review: 1 skill change(s)',
        ops: [{ op: 'patch', name: 'x' }]
      })
    );
    expect(state.items[0]).toMatchObject({
      kind: 'compression',
      action: 'skill-review',
      text: 'skill review: 1 skill change(s)',
      body: 'skill review: 1 skill change(s)'
    });
  });

  it('shows a refused compress as a compression row carrying the refusal', () => {
    const state = run(
      ev('compression', {
        action: 'compress-refused',
        args: { start: 1, end: 3, summary: 'folded' },
        result: 'range 1..3 includes the latest user message'
      })
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({
      kind: 'compression',
      action: 'compress-refused',
      body: 'range 1..3 includes the latest user message'
    });
  });

  it('folds a harness retry banner and its finish into one status row', () => {
    const state = run(
      ev('notice', { text: 'Retrying (attempt 1/3, waiting 2s)', route: 'retry', state: 'retrying' }),
      ev('notice', { text: 'Retry finished', route: 'retry', state: 'finished' }, 2),
      ev('notice', { text: 'Retrying (attempt 2/3, waiting 4s)', route: 'retry', state: 'retrying' }, 3)
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({ kind: 'notice', route: 'retry', retry: 'retrying', retryProgress: '2/3 · 4s' });
    expect(state.items[0].text).toBe('Retrying (attempt 2/3, waiting 4s)');
  });

  it('combines an interrupted error with its retry cycle and keeps the tool call separate', () => {
    const state = run(
      ev('error', { message: 'stream was interrupted: upstream error: error decoding response body' }, 1),
      ev('notice', { text: 'Retrying (attempt 1/3, waiting 2s)', route: 'retry', state: 'retrying' }, 2),
      ev('tool_started', { id: 'c1', name: 'execute', input: {} }, 3),
      ev('tool_finished', { id: 'c1', status: 'completed', output: 'ok' }, 4),
      ev('notice', { text: 'Retry finished', route: 'retry', state: 'finished' }, 5)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['notice', 'tool']);
    expect(state.items[0]).toMatchObject({
      route: 'retry',
      retry: 'finished',
      detail: 'upstream error: error decoding response body',
      retryProgress: '1/3 · 2s'
    });
  });

  it('starts a later retry cycle at the tail, not where the earlier row sat', () => {
    const state = run(
      ev('notice', { text: 'Retrying (attempt 1/3, waiting 2s)', route: 'retry', state: 'retrying' }),
      ev('notice', { text: 'Retry finished', route: 'retry', state: 'finished' }, 2),
      ev('assistant_chunk', { text: 'done' }, 3),
      ev('notice', { text: 'Retrying (attempt 1/3, waiting 2s)', route: 'retry', state: 'retrying' }, 4)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['notice', 'assistant', 'notice']);
  });

  it('renders folds as tool rows and hides nudges', () => {
    const state = run(
      ev('compression', {
        action: 'compress',
        args: { ranges: [{ start: 1, end: 40 }] },
        result: 'Folded 39 turns.'
      }),
      ev('compression', { action: 'nudge', kind: 'first', text: 'nudge: first', tokens: 210_000 }, 2)
    );
    expect(state.items[0]).toMatchObject({ kind: 'tool', tool: 'compress', output: 'Folded 39 turns.' });
    expect(state.items).toHaveLength(1);
  });

  it('merges repeated tool_started events and reads agy output objects', () => {
    const state = run(
      ev('tool_started', { id: 'c1', name: 'mcp__wick__read', input: {} }, 1),
      ev('tool_started', { id: 'c1', name: '', input: { path: 'a.rs' } }, 2),
      ev('tool_finished', { id: 'c1', status: 'completed', output: { text: 'line' } }, 3)
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({
      name: 'mcp__wick__read',
      input: '{"path":"a.rs"}',
      output: 'line',
      status: 'completed'
    });
  });

  it('streams thinking into its own live row and closes it when the turn goes idle', () => {
    const state = run(
      ev('thinking_chunk', { text: 'let me ' }, 1),
      ev('thinking_chunk', { text: 'think' }, 2),
      ev('assistant_chunk', { text: 'ok' }, 3),
      ev('status', { state: 'idle' }, 4)
    );
    expect(state.items.map((item) => item.kind)).toEqual(['thinking', 'assistant']);
    expect(state.items[0]).toMatchObject({ text: 'let me think', live: false });
    expect(state.items[1].live).toBe(false);
  });

  it('marks a failed tool and measures its elapsed time', () => {
    const state = run(
      { ...ev('tool_started', { id: 'b', name: 'bash', input: { command: 'false' } }, 1), at: 1000 },
      { ...ev('tool_finished', { id: 'b', status: 'failed', output: 'exit code: 1' }, 2), at: 3500 }
    );
    expect(state.items[0]).toMatchObject({ status: 'failed', elapsedMs: 2500 });
  });
});

describe('open snapshot', () => {
  it('seeds working status and usage that the tail window did not contain', () => {
    const windowed = run(ev('assistant_chunk', { text: 'x' }));
    expect(windowed.status).toBe('idle');
    const state = applySnapshot(windowed, {
      status: { state: 'working' },
      usage: { inputTokens: 270000, contextWindow: 1_000_000 }
    });
    expect(state.status).toBe('working');
    expect(state.usage).toEqual({ used: 270000, window: 1_000_000 });
    expect(state.items).toEqual(windowed.items);
  });

  it('keeps what the window said when the snapshot has nothing', () => {
    const windowed = run(ev('status', { state: 'working' }));
    expect(applySnapshot(windowed, { status: null, usage: null })).toEqual(windowed);
  });

  it('carries the prompt-cache counts of the latest request', () => {
    const state = applySnapshot(run(ev('status', { state: 'working' })), {
      usage: { inputTokens: 1000, cachedTokens: 600, cacheCreationTokens: 100, contextWindow: 1_000_000 }
    });
    expect(state.usage).toEqual({ used: 1000, window: 1_000_000, cachedTokens: 600, cacheCreationTokens: 100 });
  });

  it('does not close the live row when the snapshot says working', () => {
    const windowed = run(ev('assistant_chunk', { text: 'x' }));
    const state = applySnapshot(windowed, { status: { state: 'working' }, usage: null });
    expect(state.items[0]).toMatchObject({ live: true });
  });

  it('reads a cancelled status as idle', () => {
    expect(run(ev('status', { state: 'cancelled' })).status).toBe('idle');
  });
});

it('closes the live row when the open snapshot says the session is idle', () => {
  const windowed = run(ev('assistant_chunk', { text: 'replayed' }));
  const state = applySnapshot(windowed, { status: { state: 'idle' }, usage: null });
  expect(state.status).toBe('idle');
  expect(state.items[0]).toMatchObject({ live: false });
});

it('keeps repeated reviewer reports distinct and preserves metadata on delivery', () => {
  const report = { sessionId: 'child', role: 'spec', ticketPath: 'ticket.md', status: 'done', summary: 'Review complete', report: 'No findings.' };
  const state = run(ev('steer_queued', { id: 'one', text: 'same', kind: 'subagent', report }), ev('steer_queued', { id: 'two', text: 'same', kind: 'subagent', report }, 2), ev('steer_delivered', { id: 'one', route: 'injected' }, 3));
  expect(state.items).toHaveLength(2);
  expect(state.items.find((item) => item.id === 'one')).toMatchObject({ id: 'one', report, route: 'injected' });
  expect(state.items.find((item) => item.id === 'two')).toMatchObject({ id: 'two', report, route: 'pending' });
});

it('carries child title and batch through queued and delivered report events as well as replay', () => {
  const report = {
    sessionId: 'child',
    title: 'Scout: map routes',
    role: 'scout',
    ticketPath: 'ticket.md',
    status: 'done',
    summary: 'Mapped three routes',
    report: 'Body'
  };
  const queued = ev('steer_queued', { id: 'b1', text: 'report', kind: 'subagent', batch: 'fleet', report }, 1);
  const delivered = ev('steer_delivered', { id: 'b1', kind: 'subagent', text: 'report', route: 'injected', batch: 'fleet', report, imagesCount: 0 }, 2);
  const live = run(queued, delivered);
  expect(live.items).toHaveLength(1);
  expect(live.items[0]).toMatchObject({
    id: 'b1',
    batch: 'fleet',
    route: 'injected',
    report: { sessionId: 'child', title: 'Scout: map routes', role: 'scout' }
  });
  const replayed = applyEvent(emptyFeedState(), queued);
  expect(replayed.items[0]).toMatchObject({ batch: 'fleet', report: { title: 'Scout: map routes' } });
  const deliveredFirst = run(ev('steer_delivered', { id: 'b2', kind: 'subagent', text: 'standalone', route: 'idle', report: { ...report, sessionId: 'child2', title: '' } }, 1));
  expect(deliveredFirst.items[0]).toMatchObject({ report: { sessionId: 'child2' } });
  expect(deliveredFirst.items[0].report?.title).toBeUndefined();
  expect(deliveredFirst.items[0].batch).toBeUndefined();
});

it('routes every subagent role into a report and leaves an unknown role as a plain steer', () => {
  const roles = ['spec', 'standards', 'design', 'worker', 'scout', 'goldfish'];
  const queued = roles.map((role, i) =>
    ev('steer_queued', { id: `r${i}`, text: role, kind: 'subagent', report: { sessionId: `ses_${role}`, role, ticketPath: '', status: 'done', summary: role, report: 'x' } }, i + 1)
  );
  const state = run(...queued);
  expect(state.items.map((item) => item.report?.role)).toEqual(roles);
  const delivered = state.items.reduce(
    (next, item, i) => applyEvent(next, ev('steer_delivered', { id: item.id, route: 'injected' }, 100 + i)),
    state
  );
  expect(delivered.items.map((item) => item.report?.role)).toEqual(roles);
  expect(delivered.items.every((item) => item.route === 'injected')).toBe(true);
  const unknown = ev('steer_queued', { id: 'u1', text: 'unknown', kind: 'subagent', report: { sessionId: 'x', role: 'ghost', ticketPath: '', status: 'done', summary: '', report: '' } });
  expect(run(unknown).items[0].report).toBeUndefined();
});

it('replaces optimistic user and steer items in place when server events arrive', () => {
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'opt-1', kind: 'user' as const, text: 'hello', imagesCount: 2, optimistic: true },
      { id: 'opt-2', kind: 'steer' as const, text: 'wait', route: 'pending' as const, optimistic: true }
    ]
  };
  const afterPrompt = applyEvent(seeded, ev('prompt', { text: 'hello', imagesCount: 2 }, 1));
  expect(afterPrompt.items).toHaveLength(2);
  expect(afterPrompt.items[0]).toMatchObject({ id: 'opt-1', kind: 'user', text: 'hello', optimistic: false });

  const afterSteer = applyEvent(afterPrompt, ev('steer_queued', { id: 'srv-2', text: 'wait' }, 2));
  expect(afterSteer.items).toHaveLength(2);
  expect(afterSteer.items[1]).toMatchObject({ id: 'srv-2', kind: 'steer', text: 'wait', route: 'pending', optimistic: false });
});

it('keeps one row when the daemon appends the saved attachment lines', () => {
  const attachment = '\nAttached file saved at .wick/files/s1/notes.pdf';
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'opt-1', kind: 'user' as const, text: 'look at this', imagesCount: 0, optimistic: true },
      { id: 'opt-2', kind: 'steer' as const, text: 'and this', route: 'pending' as const, optimistic: true }
    ]
  };
  const afterPrompt = applyEvent(seeded, ev('prompt', { text: `look at this${attachment}`, imagesCount: 0 }, 1));
  expect(afterPrompt.items).toHaveLength(2);
  expect(afterPrompt.items[0]).toMatchObject({ id: 'opt-1', kind: 'user', text: `look at this${attachment}`, optimistic: false });

  const afterSteer = applyEvent(afterPrompt, ev('steer_queued', { id: 'srv-2', text: `and this${attachment}` }, 2));
  expect(afterSteer.items).toHaveLength(2);
  expect(afterSteer.items[1]).toMatchObject({ id: 'srv-2', kind: 'steer', text: `and this${attachment}`, optimistic: false });
});

it('merges display metadata from tool_started and tool_finished without losing title', () => {
  const state = run(
    ev('tool_started', {
      id: 'e1',
      name: 'wick_execute',
      input: { code: 'print(1)' },
      display: { title: 'Checking logs' },
    }),
    ev('tool_finished', {
      id: 'e1',
      output: '[saved exec #1]',
      display: { children: [{ name: 'read', target: 'a.log', ms: 5, status: 'completed' }] },
    }, 2)
  );
  expect(state.items[0].display).toEqual({
    title: 'Checking logs',
    children: [{ name: 'read', target: 'a.log', ms: 5, status: 'completed' }],
  });
});

it('measures thinking elapsedMs when a tool call closes the live thinking span', () => {
  const state = run(
    { ...ev('thinking_chunk', { text: 'Inspecting files.' }, 1), at: 1000 },
    { ...ev('tool_started', { id: 'r1', name: 'wick_read', input: { path: 'a.rs' } }, 2), at: 5500 }
  );
  expect(state.items[0]).toMatchObject({ kind: 'thinking', live: false, elapsedMs: 4500 });
});

describe('steer rows that arrive without their queued event', () => {
  const header = 'Sub-agent report from worker (ses_w1) for issues/01.md [done]\nall green\n\nfull body\nsecond line';

  it('formats a delivered sub-agent report even when its queued event was not loaded', () => {
    const state = run(ev('steer_delivered', { id: 'submit_1', kind: 'steer', text: header, route: 'injected' }));
    expect(state.items[0]).toMatchObject({
      kind: 'steer',
      route: 'injected',
      report: { sessionId: 'ses_w1', role: 'worker', ticketPath: 'issues/01.md', status: 'done', summary: 'all green', report: 'full body\nsecond line' }
    });
  });

  it('reads a reviewer header and a header without a ticket', () => {
    const reviewer = run(ev('steer_delivered', { id: 'a', text: 'Sub-agent report from spec reviewer (ses_r) for issues/02.md [blocked]\nneeds work\n\nbody', route: 'injected' }));
    expect(reviewer.items[0].report).toMatchObject({ role: 'spec', ticketPath: 'issues/02.md', status: 'blocked' });
    const bare = run(ev('steer_delivered', { id: 'b', text: 'Sub-agent report from scout (ses_s) [done]\nfound\n\nbody', route: 'injected' }));
    expect(bare.items[0].report).toMatchObject({ role: 'scout', ticketPath: '', summary: 'found' });
  });

  it('keeps a plain steer plain', () => {
    const state = run(ev('steer_delivered', { id: 'p', kind: 'steer', text: 'go left', route: 'injected' }));
    expect(state.items[0].report).toBeUndefined();
  });

  it('shows a queued background notice as a notice, not as a steer', () => {
    const state = run(
      ev('steer_queued', { id: 'n1', kind: 'notice', text: 'background bg_1 exited (0)\nlog: /tmp/x.log' }),
      ev('steer_delivered', { id: 'n1', kind: 'notice', route: 'injected' }, 2)
    );
    expect(state.items).toHaveLength(1);
    expect(state.items[0]).toMatchObject({ kind: 'notice', route: 'injected', text: 'background bg_1 exited (0)\nlog: /tmp/x.log' });
  });

  it('shows a delivered background notice as a notice when its queued event was not loaded', () => {
    const state = run(ev('steer_delivered', { id: 'n2', kind: 'notice', text: 'background bg_2 exited (1)', route: 'injected' }));
    expect(state.items[0]).toMatchObject({ kind: 'notice', text: 'background bg_2 exited (1)' });
  });
});

it('updates an optimistic pending steer in place when its delivered id differs', () => {
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'a', kind: 'assistant' as const, text: 'first' },
      { id: 'opt-1', kind: 'steer' as const, text: 'hold on', route: 'pending' as const, optimistic: true, imagesCount: 2 },
      { id: 'b', kind: 'assistant' as const, text: 'last' }
    ]
  };
  const next = applyEvent(seeded, ev('steer_delivered', { id: 'srv-1', kind: 'steer', text: 'hold on', route: 'injected' }, 2));
  expect(next.items).toHaveLength(3);
  expect(next.items[1]).toMatchObject({ id: 'srv-1', kind: 'steer', text: 'hold on', route: 'injected', optimistic: false, imagesCount: 2 });
});

it('matches a delivered optimistic steer when a saved attachment line is appended', () => {
  const attachment = '\nAttached file saved at .wick/files/s1/notes.pdf';
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'a', kind: 'assistant' as const, text: 'first' },
      { id: 'opt-1', kind: 'steer' as const, text: 'and this', route: 'pending' as const, optimistic: true },
      { id: 'b', kind: 'assistant' as const, text: 'last' }
    ]
  };
  const next = applyEvent(seeded, ev('steer_delivered', { id: 'srv-2', kind: 'steer', text: `and this${attachment}`, route: 'injected' }, 2));
  expect(next.items).toHaveLength(3);
  expect(next.items[1]).toMatchObject({ id: 'srv-2', kind: 'steer', text: `and this${attachment}`, route: 'injected', optimistic: false });
});

it('does not duplicate a steer when its queued event repeats or arrives late', () => {
  const repeated = run(
    ev('steer_queued', { id: 'q1', text: 'hold on' }),
    ev('steer_queued', { id: 'q1', text: 'hold on' }, 2)
  );
  expect(repeated.items).toHaveLength(1);

  const late = run(
    ev('steer_delivered', { id: 'q2', kind: 'steer', text: 'hold on', route: 'injected' }),
    ev('steer_queued', { id: 'q2', text: 'hold on' }, 2)
  );
  expect(late.items).toHaveLength(1);
  expect(late.items[0]).toMatchObject({ id: 'q2', route: 'injected', optimistic: false });
});

it('normalizes server steer route names', () => {
  const cases: Array<[string, string]> = [
    ['sent at idle', 'idle'],
    ['response head', 'injected'],
    ['woken', 'injected'],
    ['unexpected', 'injected']
  ];
  for (const [serverRoute, expected] of cases) {
    const state = run(ev('steer_delivered', { id: `r-${serverRoute}`, kind: 'steer', text: 'hold on', route: serverRoute }));
    expect(state.items[0].route).toBe(expected);
  }
});


it('matches exact ids before text fallback for duplicate queued steers', () => {
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'srv-1', kind: 'steer' as const, text: 'hold on', route: 'pending' as const },
      { id: 'srv-2', kind: 'steer' as const, text: 'hold on', route: 'pending' as const }
    ]
  };
  const delivered = applyEvent(seeded, ev('steer_delivered', { id: 'srv-1', kind: 'steer', text: 'hold on', route: 'injected' }, 2));
  expect(delivered.items).toHaveLength(2);
  expect(delivered.items[0]).toMatchObject({ id: 'srv-1', route: 'injected' });
  expect(delivered.items[1]).toMatchObject({ id: 'srv-2', route: 'pending' });

  const optimistic = {
    ...emptyFeedState(),
    items: [
      { id: 'opt-1', kind: 'steer' as const, text: 'hold on', route: 'pending' as const, optimistic: true },
      { id: 'srv-2', kind: 'steer' as const, text: 'hold on', route: 'pending' as const }
    ]
  };
  const queued = applyEvent(optimistic, ev('steer_queued', { id: 'srv-2', text: 'hold on' }, 2));
  expect(queued.items).toHaveLength(2);
  expect(queued.items[0]).toMatchObject({ id: 'opt-1', optimistic: true });
  expect(queued.items[1]).toMatchObject({ id: 'srv-2', optimistic: false });
});

it('reconciles an optimistic user bubble into a steer when steer_queued arrives', () => {
  const seeded = {
    ...emptyFeedState(),
    items: [
      { id: 'opt-1', kind: 'user' as const, text: 'follow up', imagesCount: 1, optimistic: true }
    ]
  };
  const queued = applyEvent(seeded, ev('steer_queued', { id: 'srv-9', text: 'follow up' }, 1));
  expect(queued.items).toHaveLength(1);
  expect(queued.items[0]).toMatchObject({
    id: 'srv-9',
    kind: 'steer',
    text: 'follow up',
    imagesCount: 1,
    route: 'pending',
    optimistic: false
  });
});

const eventKinds: Record<EventKind, SessionEvent> = {
  session_title: ev('session_title', { title: 'Named' }),
  status: ev('status', { state: 'working' }),
  prompt: ev('prompt', { text: 'hello' }),
  assistant_chunk: ev('assistant_chunk', { text: 'hi' }),
  thinking_chunk: ev('thinking_chunk', { text: 'thinking' }),
  tool_started: ev('tool_started', { id: 't1', name: 'bash', input: { command: 'ls' } }),
  tool_finished: ev('tool_finished', { id: 't1', result: 'ok' }),
  steer_queued: ev('steer_queued', { id: 'st1', text: 'wait' }),
  steer_delivered: ev('steer_delivered', { id: 'st1', kind: 'steer', text: 'wait', route: 'injected' }),
  notice: ev('notice', { text: 'note' }),
  compression: ev('compression', { action: 'compress', args: { ranges: [{ start: 1, end: 2 }] }, result: 'folded' }),
  usage: ev('usage', { inputTokens: 10, contextWindow: 100 }),
  error: ev('error', { message: 'boom' }),
  plugins_changed: ev('plugins_changed', { pluginId: 'craft', generation: 1 }),
  timing: ev('timing', { ms: 12 })
};

describe('EventKind exhaustiveness', () => {
  it('routes every event kind through applyEvent', () => {
    for (const event of Object.values(eventKinds)) {
      expect(() => applyEvent(emptyFeedState(), event)).not.toThrow();
    }
  });

  it('rejects an unknown event kind at the exhaustiveness guard', () => {
    expect(() => applyEvent(emptyFeedState(), ev('unknown' as EventKind, {}))).toThrow('Unhandled EventKind: unknown');
  });
});

describe('prompt origin', () => {
  it('keeps the Hermes origin of prompts and steers, and no other value', () => {
    const state = run(
      ev('prompt', { text: 'a', origin: 'hermes' }, 1),
      ev('steer_queued', { id: 's', text: 'b', origin: 'hermes' }, 2),
      ev('steer_delivered', { id: 's', kind: 'steer', text: 'b', route: 'injected', origin: 'hermes' }, 3),
      ev('steer_delivered', { id: 't', kind: 'steer', text: 'c', route: 'injected', origin: 'other' }, 4)
    );
    expect(state.items.map((item) => item.origin)).toEqual(['hermes', 'hermes', undefined]);
  });
});

describe('voice metadata', () => {
  it('marks a voiced prompt row from the event data', () => {
    const state = run(ev('prompt', { text: 'dictated words', voice: true }, 1));
    expect(state.items[0]).toMatchObject({ kind: 'user', text: 'dictated words', voice: true });
  });

  it('keeps the voice flag through optimistic steer reconciliation and delivery', () => {
    const seeded = { items: [{ id: 'opt', kind: 'steer', text: 'dictated steer', voice: true, optimistic: true }] } as FeedState;
    const queued = applyEvent(seeded, ev('steer_queued', { id: 'srv', text: 'dictated steer', voice: true }, 1));
    expect(queued.items[0]).toMatchObject({ id: 'srv', kind: 'steer', text: 'dictated steer', voice: true, optimistic: false });
    const delivered = applyEvent(queued, ev('steer_delivered', { id: 'srv', kind: 'steer', text: 'dictated steer', route: 'injected', voice: true }, 2));
    expect(delivered.items[0]).toMatchObject({ id: 'srv', kind: 'steer', text: 'dictated steer', voice: true, route: 'injected' });
  });
});
