import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FeedItem, FeedState } from '$lib/feed';
import { api } from '$lib/api';
import { toast } from '$lib/toast';
import type { ComponentProps } from 'svelte';
import type { OpenUIAction } from '$lib/openui/ActionBar.svelte';
import Feed from './Feed.svelte';
import feedSource from './Feed.svelte?raw';
import rowsSource from './FeedRows.svelte?raw';

const root = document.documentElement.style;
const state = (items: FeedItem[], status: FeedState['status'] = 'idle') => ({ items, status }) as unknown as FeedState;
const msg = (id: string): FeedItem => ({ id, kind: 'assistant', text: id }) as FeedItem;
type Equal<A, B> = (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2 ? true : false;
type Expect<T extends true> = T;
let animate: ReturnType<typeof vi.fn>;

beforeEach(() => {
  root.setProperty('--dur-emphasis', '320ms');
  root.setProperty('--dur-standard', '180ms');
  root.setProperty('--ease-smooth', 'cubic-bezier(0.22, 1, 0.36, 1)');
  animate = vi.fn(() => ({ cancel() {}, finished: Promise.resolve(), onfinish: null, currentTime: 0 }));
  Element.prototype.animate = animate as never;
});

afterEach(() => {
  for (const name of ['--dur-standard', '--dur-emphasis', '--ease-smooth']) root.removeProperty(name);
});

describe('Feed motion', () => {
  it('animates an item that streams in, not the first render', async () => {
    const view = render(Feed, { feed: state([msg('a'), msg('b'), msg('c'), msg('d')]) });
    expect(animate).not.toHaveBeenCalled();
    await view.rerender({ feed: state([msg('a'), msg('b'), msg('c'), msg('d'), msg('e')]) });
    expect(animate).toHaveBeenCalledTimes(1);
  });

  it('does not animate a bulk load into an empty feed', async () => {
    const view = render(Feed, { feed: state([]) });
    await view.rerender({ feed: state([msg('a'), msg('b'), msg('c'), msg('d')]) });
    expect(animate).not.toHaveBeenCalled();
  });
  it('centers the rows in one 820px measure without a gradient scrim', () => {
    const view = render(Feed, { feed: state([msg('a')]) });
    const measure = view.container.querySelector('.max-w-\\[820px\\]');
    expect(measure?.className).toContain('mx-auto');
    expect(view.container.querySelector('[data-testid=feed-scrim]')).toBeNull();
  });
});

describe('replay hydration', () => {
  it('skips arrive animations and missed counts while hydrating', async () => {
    const view = render(Feed, { feed: state([]), hydrating: true });
    const scroller = view.getByTestId('feed-scroller');
    Object.defineProperty(scroller, 'scrollHeight', { value: 1000, configurable: true });
    Object.defineProperty(scroller, 'clientHeight', { value: 400, configurable: true });
    Object.defineProperty(scroller, 'scrollTop', { value: 100, writable: true, configurable: true });
    await fireEvent.scroll(scroller);
    await view.rerender({ feed: state([msg('a')]), hydrating: true });
    expect(animate).not.toHaveBeenCalled();
    expect(view.queryByRole('button', { name: /new · Jump to latest/i })).toBeNull();
    await view.rerender({ feed: state([msg('a'), msg('b')]), hydrating: true });
    expect(animate).not.toHaveBeenCalled();
    expect(view.queryByRole('button', { name: /new · Jump to latest/i })).toBeNull();
    await view.rerender({ feed: state([msg('a'), msg('b'), msg('c')]), hydrating: false });
    await waitFor(() => expect(view.getByRole('button', { name: /1 new · Jump to latest/i })).toBeTruthy());
    expect(view.getByRole('button', { name: /1 new · Jump to latest/i })).toBeTruthy();
  });
});

describe('session switch', () => {
  it('drops every row when the feed resets to empty', async () => {
    const many = Array.from({ length: 12 }, (_, index) => msg(`m${index}`));
    const view = render(Feed, { feed: state(many) });
    expect(view.container.querySelectorAll('[data-index]').length).toBeGreaterThan(0);

    await view.rerender({ feed: state([]) });

    expect(view.container.querySelectorAll('[data-index]').length).toBe(0);
    expect(view.getByText(/No messages yet/)).toBeTruthy();
  });
});

describe('updated files', () => {
  const tool = (id: string): FeedItem =>
    ({
      id,
      kind: 'tool',
      tool: 'execute',
      input: '{}',
      output: 'ok',
      finished: true,
      status: 'completed',
      display: { children: [{ name: 'edit', target: 'a.ts', ms: 5, status: 'completed', files: [{ path: 'a.ts', status: 'M', added: 3, removed: 1 }] }] }
    }) as FeedItem;

  it('hides the summary while working and shows it collapsed when the turn finishes', async () => {
    const items: FeedItem[] = [
      { id: 'u', kind: 'user', text: 'go' },
      tool('t1'),
      { id: 'a', kind: 'assistant', text: 'done' }
    ];
    const view = render(Feed, { feed: state(items, 'working') });
    expect(view.queryByTestId('turn-files')).toBeNull();

    await view.rerender({ feed: state(items, 'idle') });

    const card = view.getByTestId('turn-files');
    expect(card.tagName).toBe('DETAILS');
    expect(card.hasAttribute('open')).toBe(false);
    expect(card.textContent).toContain('Updated 1 file');
    expect(card.textContent).toContain('+3');
  });
});

describe('queued steer', () => {
  const at = (view: { container: HTMLElement }, text: string) => view.container.textContent!.indexOf(text);
  const items = () =>
    [
      { id: 'a', kind: 'assistant', text: 'first' },
      { id: 's', kind: 'steer', text: 'queued words', route: 'pending' },
      { id: 'b', kind: 'assistant', text: 'last' }
    ] as FeedItem[];
  const delivered = [
    { id: 'a', kind: 'assistant', text: 'first' },
    { id: 's', kind: 'steer', text: 'queued words', route: 'injected' },
    { id: 'b', kind: 'assistant', text: 'last' }
  ] as FeedItem[];

  it('keeps a queued steer in place inside the centered measure when delivered', async () => {
    const view = render(Feed, { feed: state(items()) });
    expect(at(view, 'queued words')).toBeGreaterThan(at(view, 'first'));
    expect(at(view, 'queued words')).toBeLessThan(at(view, 'last'));
    expect(view.container.querySelector('.max-w-\\[820px\\]')?.textContent).toContain('queued words');
    await view.rerender({ feed: state(delivered) });
    expect(at(view, 'queued words')).toBeGreaterThan(at(view, 'first'));
    expect(at(view, 'queued words')).toBeLessThan(at(view, 'last'));
  });
});

describe('message type size', () => {
  it('renders user, steer and assistant text at 13.5px', () => {
    const view = render(Feed, {
      feed: state([
        { id: 'u', kind: 'user', text: 'hello' } as FeedItem,
        { id: 's', kind: 'steer', text: 'steer words', route: 'injected' } as FeedItem,
        { id: 'a', kind: 'assistant', text: 'answer' } as FeedItem
      ])
    });
    const nodes = [
      view.getByText('hello').closest('.rounded-2xl'),
      view.getByText('steer words').closest('.rounded-2xl'),
      view.getByText('answer').closest('.md')
    ];
    for (const node of nodes) expect(node?.className).toContain('text-[13.5px]');
  });
});

describe('paging', () => {
  it('offers an older page only while there is one, and asks for it', async () => {
    const onloadmore = vi.fn(async () => {});
    const view = render(Feed, { feed: state([msg('a')]), hasMore: false, onloadmore });
    expect(view.queryByTestId('load-earlier')).toBeNull();

    await view.rerender({ feed: state([msg('a')]), hasMore: true, onloadmore });
    await view.getByTestId('load-earlier').click();
    expect(onloadmore).toHaveBeenCalledTimes(1);
  });
});

it('shows each incoming sub-agent report as a compact row with a child link and toggled report details', async () => {
  const report = { sessionId: 'child', title: 'Spec: report cards', role: 'spec', ticketPath: 'ticket.md', status: 'done', summary: 'Missing acceptance check', report: '**Finding:** missing check.' };
  const view = render(Feed, { feed: state([{ id: 'submit1', kind: 'steer', route: 'pending', report }]) });
  expect(view.getByRole('link', { name: 'Spec: report cards' }).getAttribute('href')).toContain('child');
  expect(view.getByText('spec')).toBeTruthy();
  expect(view.getByText('Queued')).toBeTruthy();
  expect(view.queryByText('Sub-agent report')).toBeNull();
  expect(view.queryByText('Delivered')).toBeNull();
  expect(view.queryByText('Missing acceptance check')).toBeNull();
  await fireEvent.click(view.getByRole('button', { name: /Full report/i }));
  expect(view.getByText('Missing acceptance check')).toBeTruthy();
  expect(view.getByText('ticket.md')).toBeTruthy();
  expect(view.container.querySelector('.md strong')?.textContent).toBe('Finding:');
  expect(view.queryByText('Steer ·')).toBeNull();
});

it('renders Scout sub-agent reports with a fallback Subagent link', async () => {
  const report = { sessionId: 'ses_scout', role: 'scout', ticketPath: '', status: 'done', summary: 'Found 3 callers', report: 'Details' };
  const view = render(Feed, { feed: state([{ id: 'submit2', kind: 'steer', route: 'idle', report }]) });
  expect(view.getByRole('link', { name: 'Subagent' }).getAttribute('href')).toContain('ses_scout');
  expect(view.getByText('scout')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: /Full report/i }));
  expect(view.getByText('Found 3 callers')).toBeTruthy();
});

it('renders a combined recovery card for a retry notice, not a bubble', () => {
  const item: FeedItem = {
    id: 'retry',
    kind: 'notice',
    route: 'retry',
    retry: 'retrying',
    text: 'Retrying (attempt 1/3, waiting 2s)',
    retryProgress: '1/3 · 2s',
    detail: 'upstream error: error decoding response body'
  };
  const view = render(Feed, { feed: state([item]) });
  const row = view.getByTestId('retry-row');
  expect(row.getAttribute('data-state')).toBe('retrying');
  expect(row.textContent).toContain('Stream interrupted');
  expect(row.textContent).toContain('upstream error: error decoding response body');
  expect(row.textContent).toContain('Retrying 1/3 · 2s');
  expect(row.parentElement?.className ?? '').not.toContain('rounded-xl');
});

it('labels an old skill-review notice as a plain Context row', () => {
  const item: FeedItem = {
    id: 'c1',
    kind: 'compression',
    action: 'skill-review',
    text: 'skill review: 1 skill change(s)',
    body: 'skill review: 1 skill change(s)'
  };
  const view = render(Feed, { feed: state([item]) });
  expect(view.getByText('Context')).toBeTruthy();
  expect(view.queryByText('Skill review')).toBeNull();
});

describe('background notices', () => {
  const note = (route: FeedItem['route'] = 'injected'): FeedItem => ({
    id: 'bg1',
    kind: 'notice',
    text: 'background bg_1a2b exited (0)\nlog: /root/.local/share/wick-loop/sessions/ses_1/spill/bg_1a2b.log',
    route
  });

  it('renders a finished background job as a feed block with its log path', () => {
    const view = render(Feed, { feed: state([note()]) });
    const row = view.getByTestId('background-notice');
    expect(row.className).toContain('rounded-2xl');
    expect(view.getByText('background bg_1a2b exited (0)')).toBeTruthy();
    expect(view.getByTestId('background-notice-log').textContent).toContain('bg_1a2b.log');
    expect(view.queryByText('injected')).toBeNull();
  });

  it('still says when the notice is waiting for the model', () => {
    const view = render(Feed, { feed: state([note('pending')]) });
    expect(view.getByText('queued')).toBeTruthy();
  });
});

describe('spawn notices', () => {
  const spawn = (id: string, title: string): FeedItem => ({
    id,
    kind: 'notice',
    text: `${title} Session opened.`,
    route: 'injected'
  });

  it('renders a single spawn notice as a compact one-line row without a card border', () => {
    const view = render(Feed, { feed: state([spawn('n1', 'V1 T1_reel')]) });
    const row = view.getByTestId('spawn-notice');
    expect(row.textContent).toContain('V1 T1_reel Session opened.');
    expect(row.className).not.toContain('rounded-xl');
    expect(row.className).not.toContain('border-border');
    expect(view.queryByText('injected')).toBeNull();
    expect(view.queryByTestId('spawn-group')).toBeNull();
  });

  it('collapses consecutive spawn notices into one expandable row and toggles in place', async () => {
    const view = render(Feed, {
      feed: state([
        msg('before'),
        spawn('n1', 'V1 T1_reel'),
        spawn('n2', 'V2 T2_reel'),
        spawn('n3', 'V3 T3_reel'),
        msg('after')
      ])
    });
    const toggle = view.getByRole('button', { name: /3 sub-agents opened/i });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(view.queryByText('V1 T1_reel Session opened.')).toBeNull();

    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    const items = view.getByTestId('spawn-group').querySelectorAll('ul > li');
    expect(items).toHaveLength(3);
    expect(view.getByText('V1 T1_reel Session opened.')).toBeTruthy();
    expect(view.getByText('V2 T2_reel Session opened.')).toBeTruthy();
    expect(view.getByText('V3 T3_reel Session opened.')).toBeTruthy();

    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(view.queryByText('V1 T1_reel Session opened.')).toBeNull();
  });

  it('keeps non-consecutive spawn notices separate', () => {
    const view = render(Feed, {
      feed: state([spawn('n1', 'Scout A'), msg('mid'), spawn('n2', 'Scout B')])
    });
    expect(view.container.querySelectorAll('[data-testid="spawn-notice"]')).toHaveLength(2);
    expect(view.queryByTestId('spawn-group')).toBeNull();
  });
});

describe('consecutive sub-agent reports', () => {
  const reportItem = (id: string, role = 'scout'): FeedItem => ({
    id,
    kind: 'steer',
    route: 'injected',
    report: { sessionId: `ses_${id}`, role, ticketPath: '', status: 'done', summary: `Summary ${id}`, report: 'Body' }
  });

  it('marks consecutive report cards as grouped for tighter spacing and leaves solo reports ungrouped', () => {
    const view = render(Feed, {
      feed: state([reportItem('solo'), msg('gap'), reportItem('g1'), reportItem('g2')])
    });
    const cards = view.container.querySelectorAll('section[aria-label="Report card"]');
    expect(cards).toHaveLength(3);
    expect(cards[0].getAttribute('data-grouped')).toBeNull();
    expect(cards[1].getAttribute('data-grouped')).toBe('true');
    expect(cards[2].getAttribute('data-grouped')).toBe('true');
  });

  it('groups contiguous reports sharing a batch into one batch card and keeps other reports standalone', async () => {
    const batchItem = (id: string, title: string, status: string): FeedItem => ({
      id,
      kind: 'steer',
      route: 'pending',
      batch: 'fleet',
      report: { sessionId: `ses_${id}`, title, role: 'worker', ticketPath: '', status, summary: `Summary ${id}`, report: `Body ${id}` }
    });
    const view = render(Feed, {
      feed: state([
        batchItem('b1', 'Scout: map routes', 'done'),
        batchItem('b2', 'Worker: fix routes', 'error'),
        { id: 'solo', kind: 'steer', route: 'injected', report: { sessionId: 'ses_solo', title: 'Solo task', role: 'spec', ticketPath: '', status: 'done', summary: 'Solo', report: 'Body' } }
      ])
    });
    expect(view.container.querySelectorAll('section[aria-label="Batch report"]')).toHaveLength(1);
    expect(view.container.querySelectorAll('section[aria-label="Report card"]')).toHaveLength(1);
    expect(view.container.textContent).toContain('Batch fleet · 1/2 done');
    expect(view.getByText('· 1 failed')).toBeTruthy();
    expect(view.getByRole('link', { name: 'Scout: map routes' })).toBeTruthy();
    expect(view.getByRole('link', { name: 'Worker: fix routes' })).toBeTruthy();
    expect(view.getByRole('link', { name: 'Solo task' })).toBeTruthy();
    expect(view.getAllByRole('button', { name: /Full report/i })).toHaveLength(3);
  });
});

describe('jump to latest', () => {
  it('floats the pill over the bottom of the scroller instead of taking a strip of its own', async () => {
    root.removeProperty('--dur-standard');
    const view = render(Feed, { feed: state([msg('a'), msg('b')]) });
    const scroller = view.getByTestId('feed-scroller');
    expect(view.queryByRole('button', { name: /Jump to latest/i })).toBeNull();
    expect(scroller.className).toContain('pb-6');

    Object.defineProperty(scroller, 'scrollHeight', { value: 1000, configurable: true });
    Object.defineProperty(scroller, 'clientHeight', { value: 400, configurable: true });
    Object.defineProperty(scroller, 'scrollTop', { value: 100, writable: true, configurable: true });
    await fireEvent.scroll(scroller);

    const jump = view.getByRole('button', { name: /Jump to latest/i });
    expect(jump.className).toContain('bg-surface-1');
    expect(jump.className).toContain('border');
    expect(jump.parentElement?.className).toContain('absolute');

    await fireEvent.click(jump);
    expect(scroller.className).toContain('pb-6');
    await waitFor(() => expect(view.queryByRole('button', { name: /Jump to latest/i })).toBeNull());
  });
});

describe('find jump', () => {
  it('scrolls to the matched row and flashes it', async () => {
    const many = Array.from({ length: 8 }, (_, index) => msg(`m${index}`));
    const view = render(Feed, { feed: state(many) });
    await view.rerender({ feed: state(many), findJump: { id: 'm2', n: 1 } });
    await waitFor(() => expect(view.container.querySelector('[data-flash="true"]')).toBeTruthy());
  });
});

describe('tool work fold', () => {
  const script = (id: string, code: string, extra: Partial<FeedItem> = {}) =>
    ({ id, kind: 'tool', tool: 'execute', input: JSON.stringify({ code }), output: 'ok', finished: true, status: 'completed', elapsedMs: 2000, ...extra }) as FeedItem;

  it('shows the live line and a clickable active call row while a call runs', () => {
    const view = render(Feed, {
      feed: state([script('a', '# Reading the test'), script('b', '# Fixing the hint', { finished: false, status: 'running', elapsedMs: 0 })])
    });
    const line = view.getByTestId('live-line');
    expect(line.textContent).toContain('Working');
    const feedEl = view.getAllByTestId('tool-feed').at(-1)!;
    expect(feedEl.textContent).toContain('Fixing the hint');
  });

  it('shows every execute comment line on the live line', () => {
    const view = render(Feed, {
      feed: state([script('a', '# Reading the test\n# Then fixing the hint', { finished: false, status: 'running', elapsedMs: 0 })])
    });
    const line = view.getByTestId('live-line');
    expect(line.textContent).toContain('Working');
    const feedEl = view.getAllByTestId('tool-feed').at(-1)!;
    expect(feedEl.textContent).toContain('Reading the test');
    expect(feedEl.textContent).toContain('Then fixing the hint');
  });

  it('folds a finished block into one hairline that opens the rows', async () => {
    const view = render(Feed, { feed: state([script('a', '# Reading the test'), script('b', '# Fixing the hint'), msg('done')]) });
    expect(view.queryByTestId('live-line')).toBeNull();
    const fold = view.getByTestId('work-fold');
    expect(fold.textContent).toContain('Worked for 4s · 2 scripts · 2 calls');
    expect(view.queryByTestId('tool-feed')).toBeNull();
    await fireEvent.click(fold);
    expect(view.getByTestId('tool-feed')).toBeTruthy();
    expect(view.getByText('done')).toBeTruthy();
  });

  it('keeps the live line between two calls while the session works', () => {
    const feed = { items: [script('a', '# Reading the test')], status: 'working' } as unknown as FeedState;
    const view = render(Feed, { feed });
    expect(view.getByTestId('live-line').textContent).toContain('Working');
    expect(view.getAllByTestId('tool-feed').at(-1)!.textContent).toContain('Reading the test');
    expect(view.queryByTestId('work-fold')).toBeNull();
  });
});

describe('message actions', () => {
  it('copies an assistant message from its hover action', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text: 'Copy me' } as FeedItem]) });
    await fireEvent.click(view.getByRole('button', { name: 'Copy message' }));
    expect(writeText).toHaveBeenCalledWith('Copy me');
  });

  it('copies a user message from its hover action', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const view = render(Feed, { feed: state([{ id: 'u', kind: 'user', text: 'Remember this' } as FeedItem]) });
    await fireEvent.click(view.getByRole('button', { name: 'Copy message' }));
    expect(writeText).toHaveBeenCalledWith('Remember this');
  });

  it('copies a fenced block without its wording leaking into the clipboard', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const text = 'Run it:\n\n```sh\nwick status\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    await fireEvent.click(view.getByRole('button', { name: 'Copy code' }));
    expect(writeText).toHaveBeenCalledWith('wick status\n');
  });
});

describe('Hermes bridge messages', () => {
  const footer =
    '\n\n[hermes-bridge] from Hermes session local-1. To reply, inside execute call:\ntools.call("plugin.hermes-bridge.hermes_send", text="<your reply>")\nReply only when you have a substantive answer.';
  const cli = '\n\n[bridge] To reply to Hermes (session local-1) run in shell: hermes-wake "x"';

  it.each([
    ['user', footer],
    ['steer', footer],
    ['user', cli],
    ['steer', '\n\n[bridge] from Hermes'],
    ['user', '']
  ])('labels a %s prompt and hides its footer', async (kind, end) => {
    const view = render(Feed, { feed: state([{ id: 'h', kind, origin: 'hermes', text: `Ship **it**${end}` } as FeedItem]) });
    const row = view.getByTestId('hermes-message');
    await fireEvent.click(view.getByRole('button', { name: /Message from Hermes/ }));
    expect(row.querySelector('.md strong')?.textContent).toBe('it');
    expect(row.textContent).not.toContain('To reply');
  });

  it('shows a typed prompt that ends with the footer as typed', () => {
    const view = render(Feed, { feed: state([{ id: 'u', kind: 'user', text: `Why this?${footer}` } as FeedItem]) });
    expect(view.queryByTestId('hermes-message')).toBeNull();
  });
});

describe('delivered steer alignment', () => {
  it('aligns a delivered steer bubble on the right inside a flex-end wrapper', () => {
    const view = render(Feed, {
      feed: state([
        { id: 'u1', kind: 'user', text: 'first prompt' } as FeedItem,
        { id: 'st1', kind: 'steer', route: 'delivered', text: 'steer this way' } as unknown as FeedItem
      ])
    });
    const bubble = view.getByText('steer this way');
    const wrapper = bubble.closest('.justify-end');
    expect(wrapper).toBeTruthy();
    expect(wrapper?.className).toContain('flex');
    expect(wrapper?.className).toContain('w-full');
    expect(bubble.closest('.group\\/steer')?.className).toContain('max-w-[85%]');
  });
});

describe('user bubble width', () => {
  it('right-aligns a full-width flex row and wraps user text up to 85%', () => {
    const view = render(Feed, {
      feed: state([
        { id: 'u1', kind: 'user', text: 'yes' } as FeedItem,
        { id: 'u2', kind: 'user', text: 'a longer prompt with enough words to wrap naturally' } as FeedItem
      ])
    });
    const wrappers = [...view.container.querySelectorAll('.group\\/msg')];
    expect(wrappers).toHaveLength(2);
    for (const wrapper of wrappers) {
      expect(wrapper.className).toContain('flex w-full justify-end');
      expect(wrapper.className).toContain('flex-col items-end');
      expect(wrapper.className).not.toContain('self-end');
      const bubble = wrapper.querySelector('div');
      expect(bubble?.className).toContain('max-w-[85%]');
      expect(bubble?.className).toContain('wrap-break-word');
      expect(bubble?.className).not.toContain('max-w-[85vw]');
      expect(bubble?.className).not.toContain('sm:max-w-[85%]');
      expect(wrapper.innerHTML).not.toContain('[overflow-wrap:anywhere]');
    }
  });
});

describe('OpenUI blocks in assistant turns', () => {
  it('renders prose and a closed openui block from one assistant message', () => {
    const text = 'Here is the status:\n\n```openui\nroot = MetricGrid([{label: "Saved", value: "42%"}, {label: "Cost", value: "$0.12", delta: "-8%"}])\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    expect(view.getByText('Here is the status:')).toBeTruthy();
    expect(view.getByTestId('openui-block')).toBeTruthy();
    expect(view.getByText('Saved')).toBeTruthy();
    expect(view.getByText('42%')).toBeTruthy();
    expect(view.getByText('-8%')).toBeTruthy();
    expect(view.getByRole('button', { name: 'Copy message' })).toBeTruthy();
  });

  it('progressively renders a live streaming openui fence without generic chrome', () => {
    const text = 'Checking metrics...\n\n```openui\nroot = MetricGrid([{label: "Saved", value: "42%"}])';
    const feed = { items: [{ id: 'live', kind: 'assistant', text, live: true }], status: 'working' } as unknown as FeedState;
    const view = render(Feed, { feed });
    expect(view.getByTestId('openui-block')).toBeTruthy();
    expect(view.getByText('Saved')).toBeTruthy();
    expect(view.getByText('42%')).toBeTruthy();
    expect(view.queryByText('OPENUI')).toBeNull();
    expect(view.queryByText('streaming')).toBeNull();
  });

  it('shows a streaming shimmer for an unparseable in-progress openui fence', () => {
    const text = 'Starting...\n\n```openui\nroot = ';
    const feed = { items: [{ id: 'live', kind: 'assistant', text, live: true }], status: 'working' } as unknown as FeedState;
    const view = render(Feed, { feed });
    expect(view.getByTestId('openui-block')).toBeTruthy();
    expect(view.getByTestId('openui-streaming')).toBeTruthy();
  });

  it('wires ActionBar clicks to onaction', async () => {
    const onaction = vi.fn();
    const text = '```openui\nroot = ActionBar([{label: "Run tests", prompt: "Run the full test suite"}])\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]), onaction });
    await fireEvent.click(view.getByRole('button', { name: 'Run tests' }));
    expect(onaction).toHaveBeenCalledWith('Run the full test suite');
  });

  it('types onaction with the OpenUI action result contract', async () => {
    type FeedOnAction = NonNullable<ComponentProps<typeof Feed>['onaction']>;
    type Contract = Expect<Equal<FeedOnAction, OpenUIAction>>;
    const contract: Contract = true;
    const onaction: FeedOnAction = async (prompt) => ({ ok: false, message: prompt });
    expect(contract).toBe(true);
    expect(await onaction('blocked')).toEqual({ ok: false, message: 'blocked' });
  });

  it('sends an action prompt without a redundant success toast', async () => {
    const prompt = vi.spyOn(api, 'prompt').mockResolvedValue(undefined as never);
    const success = vi.spyOn(toast, 'success');
    const text = '```openui\nroot = ActionBar([{label: "Run tests", prompt: "Run the full test suite"}])\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]), sessionId: 'ses_1' });
    await fireEvent.click(view.getByRole('button', { name: 'Run tests' }));
    await waitFor(() => expect(prompt).toHaveBeenCalledWith('ses_1', 'Run the full test suite', []));
    expect(success).not.toHaveBeenCalled();
  });

  it('copies the action prompt when no session or onaction is available', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const text = '```openui\nroot = ActionBar([{label: "Copy me", prompt: "Use this prompt"}])\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    await fireEvent.click(view.getByRole('button', { name: 'Copy me' }));
    expect(writeText).toHaveBeenCalledWith('Use this prompt');
  });
});


describe('hidden Notify blocks in Feed', () => {
  it('renders prose without Notify text or an extra row and hides Copy text from clipboard', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const text = 'All checks passed.\n\n```openui\nroot = Notify("Checks green", "12 passed")\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    expect(view.getByText('All checks passed.')).toBeTruthy();
    expect(view.container.textContent).not.toContain('Notify');
    expect(view.container.textContent).not.toContain('Checks green');
    expect(view.container.querySelectorAll('.group\\/msg')).toHaveLength(1);
    await fireEvent.click(view.getByRole('button', { name: 'Copy message' }));
    expect(writeText).toHaveBeenCalledWith('All checks passed.');
  });

  it('omits a Notify-only reply row and Copy button', () => {
    const text = '```openui\nroot = Notify("Only", "Hidden")\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    expect(view.container.textContent).not.toContain('Notify');
    expect(view.container.querySelector('.group\\/msg')).toBeNull();
    expect(view.queryByRole('button', { name: 'Copy message' })).toBeNull();
  });

  it('does not add a trailing live beam for a hidden Notify-only reply', () => {
    const text = '```openui\nroot = Notify("Only", "Hidden")\n```';
    const feed = { items: [{ id: 'live', kind: 'assistant', text, live: true }], status: 'working' } as unknown as FeedState;
    const view = render(Feed, { feed });
    expect(view.container.textContent).not.toContain('Notify');
    expect(view.container.querySelector('.stream-beam')).toBeNull();
    expect(view.queryByRole('button', { name: 'Copy message' })).toBeNull();
  });

  it('omits Notify between prose and a visible OpenUI block without extra rows', () => {
    const text = 'Intro\n\n```openui\nroot = Notify("Hidden", "Alert")\n```\n\n```openui\nroot = Callout("info", "Visible", "Body")\n```';
    const view = render(Feed, { feed: state([{ id: 'a', kind: 'assistant', text } as FeedItem]) });
    expect(view.getByText('Intro')).toBeTruthy();
    expect(view.getByText('Visible')).toBeTruthy();
    expect(view.container.textContent).not.toContain('Notify');
    expect(view.container.querySelectorAll('.group\\/msg')).toHaveLength(1);
  });
});

describe('feed split', () => {
  it('keeps virtualizer and scroll state in Feed.svelte and row rendering in FeedRows.svelte', () => {
    expect(feedSource).toMatch(/from '\.\/FeedRows\.svelte'/);
    expect(feedSource).not.toMatch(/splitOpenUIBlocks|renderMarkdown|WorkFold/);
    expect(rowsSource).not.toMatch(/@tanstack\/svelte-virtual|createVirtualizer|scrollTop/);
    expect(rowsSource).toMatch(/splitOpenUIBlocks/);
  });
});


describe('Grill answers in Feed', () => {
  const grillBlock = (title: string, question = 'Where should cards live?') =>
    '```openui\nroot = Grill(' +
    JSON.stringify(title) +
    ', [{question: ' +
    JSON.stringify(question) +
    ', options: [{label: "Inline feed", detail: "In the feed"}, {label: "Composer", detail: "Bottom"}]}])\n```';
  const toolItem = (id: string): FeedItem =>
    ({
      id,
      kind: 'tool',
      tool: 'execute',
      input: '{}',
      output: 'ok',
      finished: true,
      status: 'completed',
      display: { children: [{ name: 'read', target: 'a.ts', ms: 5, status: 'completed', files: [] }] }
    }) as FeedItem;

  it('collapses a paired user reply, expands raw text, copies it and restores the Grill card', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const replyText = 'Grill answers: Round 1\n1a';
    const items: FeedItem[] = [
      { id: 'a1', kind: 'assistant', text: grillBlock('Round 1') } as FeedItem,
      { id: 'a2', kind: 'assistant', text: 'Later assistant note' } as FeedItem,
      toolItem('t1'),
      { id: 'u1', kind: 'user', text: replyText } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    const pill = view.getByTestId('grill-answers-sent');
    expect(pill.textContent).toContain('Answers sent');
    expect(pill.getAttribute('aria-expanded')).toBe('false');
    expect(view.container.querySelector('#grill-answers-u1')).toBeNull();
    expect(view.getByText('Answers sent to the agent')).toBeTruthy();
    expect(view.getByText('1. Where should cards live?: A · Inline feed — In the feed')).toBeTruthy();

    await fireEvent.click(pill);
    expect(pill.getAttribute('aria-expanded')).toBe('true');
    const panel = view.container.querySelector('#grill-answers-u1');
    expect(panel?.textContent).toContain(replyText);
    const copy = panel?.querySelector<HTMLButtonElement>('button[aria-label="Copy message"]');
    expect(copy).toBeTruthy();
    await fireEvent.click(copy!);
    expect(writeText).toHaveBeenCalledWith(replyText);
  });

  it('keeps mismatched, legacy and unpaired replies as normal bubbles', () => {
    const items: FeedItem[] = [
      { id: 'a1', kind: 'assistant', text: grillBlock('Round 1') } as FeedItem,
      { id: 'u-title', kind: 'user', text: 'Grill answers: Other round\n1a' } as FeedItem,
      { id: 'u-count', kind: 'user', text: 'Grill answers: Round 1\n1a\n2b' } as FeedItem,
      { id: 'u-legacy', kind: 'user', text: 'Grill answers: Round 1\n1. Where?: A · Inline feed' } as FeedItem,
      { id: 'a2', kind: 'assistant', text: 'No Grill in this message' } as FeedItem,
      { id: 'u-none', kind: 'user', text: 'Grill answers: Later\n1a' } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    expect(view.queryByTestId('grill-answers-sent')).toBeNull();
    expect(view.queryByText('Answers sent to the agent')).toBeNull();
    expect(view.container.textContent).toContain('Grill answers: Other round');
    expect(view.container.textContent).toContain('Grill answers: Round 1');
    expect(view.container.textContent).toContain('Grill answers: Later');
  });

  it('passes separate replies to different Grill cards in one assistant item', () => {
    const text = `Intro\n\n${grillBlock('Round 1', 'First question')}\n\nMiddle\n\n${grillBlock('Round 2', 'Second question')}`;
    const items: FeedItem[] = [
      { id: 'a1', kind: 'assistant', text } as FeedItem,
      { id: 'u1', kind: 'user', text: 'Grill answers: Round 1\n1b' } as FeedItem,
      { id: 'u2', kind: 'user', text: 'Grill answers: Round 2\n1a' } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    expect(view.getAllByTestId('grill-answers-sent')).toHaveLength(2);
    expect(view.getAllByText('Answers sent to the agent')).toHaveLength(2);
    expect(view.getByText('1. First question: B · Composer — Bottom')).toBeTruthy();
    expect(view.getByText('1. Second question: A · Inline feed — In the feed')).toBeTruthy();
  });

  it('resolves duplicate replies to the latest reply for the card', () => {
    const items: FeedItem[] = [
      { id: 'a1', kind: 'assistant', text: grillBlock('Round 1') } as FeedItem,
      { id: 'u1', kind: 'user', text: 'Grill answers: Round 1\n1a' } as FeedItem,
      { id: 'u2', kind: 'user', text: 'Grill answers: Round 1\n1b' } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    expect(view.getAllByTestId('grill-answers-sent')).toHaveLength(2);
    expect(view.getByText('1. Where should cards live?: B · Composer — Bottom')).toBeTruthy();
    expect(view.queryByText('1. Where should cards live?: A · Inline feed — In the feed')).toBeNull();
  });

  it('moves the Steer label and route chip inside a paired steer pill', async () => {
    const text = 'Grill answers: Round 1\n1b';
    const items: FeedItem[] = [
      { id: 'a1', kind: 'assistant', text: grillBlock('Round 1') } as FeedItem,
      { id: 's1', kind: 'steer', text, route: 'injected' } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    const pill = view.getByTestId('grill-answers-sent');
    expect(pill.textContent).toContain('Answers sent');
    expect(pill.textContent).toContain('Steer');
    expect(pill.querySelector('.chip')?.textContent?.trim()).toBe('injected');
    expect(view.getAllByText('Steer')).toHaveLength(1);
    await fireEvent.click(pill);
    expect(view.container.querySelector('#grill-answers-s1')?.textContent).toContain(text);
    expect(view.getByText('1. Where should cards live?: B · Composer — Bottom')).toBeTruthy();
  });

  it('shows a Voice badge on dictated user and steer bubbles and copies clean text', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const items: FeedItem[] = [
      { id: 'u1', kind: 'user', text: 'dictated words', voice: true } as FeedItem,
      { id: 's1', kind: 'steer', text: 'dictated steer', voice: true, route: 'injected' } as FeedItem
    ];
    const view = render(Feed, { feed: state(items) });
    expect(view.getByText('dictated words')).toBeTruthy();
    expect(view.queryByText(/\[Note:/)).toBeNull();
    expect(view.getAllByText('Voice')).toHaveLength(2);
    await fireEvent.click(view.getByRole('button', { name: 'Copy message' }));
    expect(writeText).toHaveBeenCalledWith('dictated words');
  });
});

describe('load and empty states', () => {
  it('shows a transcript skeleton while replay hydrates instead of an empty transcript', async () => {
    const view = render(Feed, { feed: state([]), hydrating: true });
    expect(view.getByRole('status', { name: 'Loading transcript' })).toBeTruthy();
    expect(view.queryByText(/No messages yet/)).toBeNull();
    await view.rerender({ feed: state([]), hydrating: false });
    expect(view.queryByRole('status', { name: 'Loading transcript' })).toBeNull();
    expect(view.getByText('No messages yet')).toBeTruthy();
    expect(view.getByText('Send a prompt to start the Session.')).toBeTruthy();
    expect(view.container.querySelector('[data-empty-state] svg')).toBeTruthy();
  });
});
