import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { hasGrillAnswers } from '../docs';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import OpenUIBlock from './OpenUIBlock.svelte';
import corpus from './notify-corpus.json';
import { scanOpenUIBlocks, splitOpenUIBlocks, stripNotifyBlocks } from './parser';
import { issueLibrary, parseIssueOpenUI } from './issueLibrary';
import { ISSUE_CONTEXT, issueContextDefaults } from './issueContext';

const metricSource = 'root = MetricGrid([{label: "Saved", value: "42%"}, {label: "Cost", value: "$0.12", delta: "-8%"}, {label: "Jobs", value: "12", delta: "+3"}])';

beforeEach(() => {
  Element.prototype.animate = vi.fn(() => ({
    cancel() {},
    finished: Promise.resolve(),
    onfinish: null,
    currentTime: 0
  })) as never;
});

describe('splitOpenUIBlocks', () => {
  it('splits a closed openui fence out of surrounding markdown', () => {
    const text = 'Before the block\n\n```openui\n' + metricSource + '\n```\n\nAfter the block';
    const parts = splitOpenUIBlocks(text);
    expect(parts.map((part) => part.kind)).toEqual(['markdown', 'openui', 'markdown']);
    expect(parts[0]).toEqual({ kind: 'markdown', text: 'Before the block\n' });
    expect(parts[1]).toEqual({ kind: 'openui', source: metricSource, closed: true });
    expect(parts[2]).toEqual({ kind: 'markdown', text: '\nAfter the block' });
  });

  it('tracks an in-progress streaming fence that has no closing marker', () => {
    const text = 'Intro\n\n```openui\nroot = MetricGrid([{label: "Saved", value: "42%"';
    const parts = splitOpenUIBlocks(text);
    expect(parts).toEqual([
      { kind: 'markdown', text: 'Intro\n' },
      { kind: 'openui', source: 'root = MetricGrid([{label: "Saved", value: "42%"', closed: false }
    ]);
  });

  it('never splits language fences such as ts, rust or json', () => {
    const text = [
      '```ts',
      '```openui',
      'const x = 1;',
      '```',
      '',
      '```rust',
      'fn main() {}',
      '```',
      '',
      '```json',
      '{"a": 1}',
      '```'
    ].join('\n');
    const parts = splitOpenUIBlocks(text);
    expect(parts).toHaveLength(1);
    expect(parts[0].kind).toBe('markdown');
    expect((parts[0] as { text: string }).text).toContain('const x = 1;');
    expect((parts[0] as { text: string }).text).toContain('fn main() {}');
    expect((parts[0] as { text: string }).text).toContain('{"a": 1}');
  });
});

describe('hidden Notify blocks', () => {
  for (const c of corpus) {
    it(`scans, splits and strips corpus case ${c.name}`, () => {
      const scanned = scanOpenUIBlocks(c.input);
      expect(scanned.map(({ kind, source, closed }) => ({ kind, source, closed }))).toEqual(c.segments);
      let previousEnd = 0;
      for (const seg of scanned) {
        expect(seg.start).toBeGreaterThanOrEqual(previousEnd);
        expect(seg.end).toBeGreaterThanOrEqual(seg.start);
        expect(seg.end).toBeLessThanOrEqual(c.input.length);
        if (seg.kind === 'markdown') expect(c.input.slice(seg.start, seg.end)).toBe(seg.source);
        else expect(c.input.slice(seg.start, seg.end)).toContain(seg.source);
        previousEnd = seg.end;
      }
      expect(splitOpenUIBlocks(c.input).map((part) => part.kind)).toEqual(c.segments.filter((seg) => seg.kind !== 'notify').map((seg) => seg.kind));
      const stripped = stripNotifyBlocks(c.input);
      expect(stripped.trim()).toBe(c.visible.trim());
      if (c.visible.trim() === '') expect(stripped).toBe('');
    });
  }

  it('reports offsets for fence spans and unclosed blocks', () => {
    const closedText = 'A\n\n```openui\nroot = Callout("info", "T", "B")\n```\n\n```openui\nroot = Notify("T", "B")\n```\n\nZ';
    const closedSegments = scanOpenUIBlocks(closedText);
    expect(closedSegments.map((seg) => seg.kind)).toEqual(['markdown', 'openui', 'notify', 'markdown']);
    const notify = closedSegments.find((seg) => seg.kind === 'notify')!;
    expect(notify.closed).toBe(true);
    expect(closedText.slice(notify.start, notify.end)).toBe('```openui\nroot = Notify("T", "B")\n```\n');
    const unclosedText = 'Working\n\n```openui\nroot = Notify("Partial", "stream';
    const unclosed = scanOpenUIBlocks(unclosedText).find((seg) => seg.kind === 'notify')!;
    expect(unclosed.closed).toBe(false);
    expect(unclosed.end).toBe(unclosedText.length);
  });

  it('preserves every non-Notify byte and strips multiple notify blocks', () => {
    expect(stripNotifyBlocks('α\n\n```openui\nroot = Notify("T", "B")\n```\n\nβ')).toBe('α\n\nβ');
    expect(stripNotifyBlocks('Before\n\n```openui\nroot = Notify("Mid", "Alert")\n```\n\nAfter')).toBe('Before\n\nAfter');
    expect(stripNotifyBlocks('```openui\nroot = Notify("A", "1")\n```\n\n```openui\nroot = Notify("B", "2")\n```')).toBe('');
  });
});

describe('OpenUIBlock component rendering', () => {
  it('renders MetricGrid cards with labels, values and delta pill tones', () => {
    const view = render(OpenUIBlock, { source: metricSource, closed: true });
    expect(screen.getByText('Saved')).toBeTruthy();
    expect(screen.getByText('42%')).toBeTruthy();
    expect(screen.getByText('$0.12')).toBeTruthy();
    expect(screen.getByText('-8%').className).toContain('text-[#EEA78C]');
    expect(screen.getByText('+3').className).toContain('text-status-done');
    expect(view.container.querySelector('.grid')?.className).toContain('sm:grid-cols-2');
  });

  it('renders DataTable headers and rows in a rounded scroll container', () => {
    const source = 'root = DataTable(["Endpoint", "Status"], [["/api/health", "ok"], ["/api/sessions", 200]])';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(screen.getByText('Endpoint')).toBeTruthy();
    expect(screen.getByText('/api/health')).toBeTruthy();
    expect(screen.getByText('200')).toBeTruthy();
    expect(view.container.querySelector('.overflow-x-auto')).toBeTruthy();
    expect(view.container.querySelectorAll('tbody tr')).toHaveLength(2);
  });

  it('renders Callout tones with title and body', () => {
    const view = render(OpenUIBlock, {
      source: 'root = Callout("warn", "Heads up", "Disk usage is high")',
      closed: true
    });
    const note = screen.getByRole('note');
    expect(screen.getByText('Disk usage is high')).toBeTruthy();
    expect(note.className).toContain('border-[#F5A524]/30');
    expect(note.firstElementChild?.className).toContain('bg-[#F5A524]');
  });

  it('renders BarChart bars with computed and explicit percentages', () => {
    const source = 'root = BarChart("Tokens", [{label: "input", value: 64, percent: 43}, {label: "output", value: 25}])';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(screen.getByText('Tokens')).toBeTruthy();
    expect(screen.getByText('64 · 43%')).toBeTruthy();
    expect(screen.getByText('25')).toBeTruthy();
    const fills = [...view.container.querySelectorAll<HTMLElement>('.h-full')].map((el) => el.style.width);
    expect(fills).toEqual(['43%', '39.0625%']);
  });

  it('renders ActionBar pills and sends the action prompt on click', async () => {
    const onaction = vi.fn();
    const source = 'root = ActionBar([{label: "Run checks", prompt: "Run the full test suite"}, {label: "Explain", prompt: "Explain the failure"}])';
    render(OpenUIBlock, { source, closed: true, onaction });
    const button = screen.getByRole('button', { name: 'Run checks' });
    expect(button.className).toContain('rounded-full');
    await fireEvent.click(button);
    expect(onaction).toHaveBeenCalledWith('Run the full test suite');
  });
});

describe('OpenUIBlock Grill flow', () => {
  const grillSource = 'root = Grill("Round 1", [{question: "Where should cards live?", helper: "Pick a home", options: [{label: "Inline feed", detail: "In the feed", recommended: true}, {label: "Composer", detail: "Bottom"}]}, {question: "After sending?", options: [{label: "Collapse", recommended: true}, {label: "Keep open"}]}])';

  it('renders a Grill card without the generic OPENUI header and marks the recommendation', () => {
    const view = render(OpenUIBlock, { source: grillSource, closed: true });
    expect(view.getByTestId('grill')).toBeTruthy();
    expect(view.queryByText('OPENUI')).toBeNull();
    expect(screen.getByText('✦ Recommended')).toBeTruthy();
    expect(screen.getByText('Question 1 of 2')).toBeTruthy();
    expect(screen.getByText('Pick a home')).toBeTruthy();
  });

  it('marks only the current question before the next one is answered', async () => {
    render(OpenUIBlock, { source: grillSource, closed: true });
    const segments = () =>
      Array.from(screen.getByTestId('grill').querySelectorAll('div.flex.gap-1 > span')) as HTMLElement[];
    expect(segments()[0].className).toContain('bg-[#EB5324]');
    expect(segments()[1].className).toContain('bg-white/[0.10]');
    await fireEvent.click(screen.getByRole('button', { name: /Inline feed/ }));
    expect(segments()[0].className).toContain('bg-[#3ECF8E]');
    expect(segments()[1].className).toContain('bg-white/[0.10]');
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    expect(segments()[1].className).toContain('bg-[#EB5324]');
  });

  it('advances through custom and skipped answers, adds broader clarification and sends the compact Session prompt once', async () => {
    const onaction = vi.fn().mockResolvedValue({ ok: true });
    render(OpenUIBlock, { source: grillSource, closed: true, onaction });
    await fireEvent.input(screen.getByLabelText('Custom answer'), { target: { value: 'Use a dropdown' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send answer' }));
    expect(screen.getByText('Question 2 of 2')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));

    const textarea = screen.getByLabelText('Anything else to clarify?');
    await fireEvent.input(textarea, { target: { value: 'Keep it short please' } });
    expect(onaction).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(onaction).toHaveBeenCalledTimes(1));
    expect(onaction).toHaveBeenCalledWith(
      'Grill answers: Round 1\n1: Use a dropdown\n2 skipped\nAlso: Keep it short please'
    );
  });

  it('keeps typed text as an option note and toggles a selected option back to a custom answer', async () => {
    render(OpenUIBlock, { source: grillSource, closed: true });
    expect(screen.getByLabelText('Custom answer')).toBeTruthy();
    expect(screen.getByText('CUSTOM')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: /Inline feed/ }));
    const note = screen.getByLabelText('Answer note') as HTMLInputElement;
    expect(screen.getByText('NOTE')).toBeTruthy();
    expect(screen.queryByText('CUSTOM')).toBeNull();
    expect(note.placeholder).toBe('Add a note…');

    await fireEvent.input(note, { target: { value: 'Keep it compact' } });
    expect(screen.getByRole('button', { name: /Inline feed/ }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByLabelText('Answer note')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: /Composer/ }));
    expect((screen.getByLabelText('Answer note') as HTMLInputElement).value).toBe('Keep it compact');
    expect(screen.getByRole('button', { name: /Composer/ }).getAttribute('aria-pressed')).toBe('true');

    await fireEvent.click(screen.getByRole('button', { name: /Composer/ }));
    expect(screen.getByLabelText('Custom answer')).toBeTruthy();
    expect(screen.getByText('CUSTOM')).toBeTruthy();
    expect((screen.getByLabelText('Custom answer') as HTMLInputElement).value).toBe('Keep it compact');

    await fireEvent.click(screen.getByRole('button', { name: /Inline feed/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    expect(screen.getByText('Question 2 of 2')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByLabelText('Custom answer')).toBeTruthy();
    expect((screen.getByLabelText('Custom answer') as HTMLInputElement).value).toBe('');
    expect(screen.getByRole('button', { name: /Inline feed/ }).getAttribute('aria-pressed')).toBe('false');
  });

  it('sends compact Session answers, stays pending until a matching reply arrives, then renders reply-derived rows', async () => {
    const onaction = vi.fn().mockResolvedValue({ ok: true });
    const view = render(OpenUIBlock, { source: grillSource, closed: true, onaction });
    await fireEvent.click(screen.getByRole('button', { name: /Inline feed/ }));
    await fireEvent.input(screen.getByLabelText('Answer note'), { target: { value: '  keep it small  ' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), {
      target: { value: ' Keep it short please ' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(onaction).toHaveBeenCalledTimes(1));
    expect(onaction.mock.calls[0]?.[0]).toBe(
      'Grill answers: Round 1\n1a — keep it small\n2 skipped\nAlso: Keep it short please'
    );
    const pendingButton = screen.getByRole('button', { name: 'Sending answers…' });
    expect(pendingButton.hasAttribute('disabled')).toBe(true);
    expect(screen.queryByText('Answers sent to the agent')).toBeNull();

    await view.rerender({ reply: 'Grill answers: Different title\n1a\n2 skipped' });
    expect(screen.queryByText('Answers sent to the agent')).toBeNull();
    expect(screen.getByRole('button', { name: 'Sending answers…' })).toBeTruthy();

    await view.rerender({
      reply: 'Grill answers: Round 1\n1a — keep it small\n2 skipped\nAlso: Keep it short please'
    });
    expect(screen.getByText('Answers sent to the agent')).toBeTruthy();
    expect(screen.getByText('2/2 sent')).toBeTruthy();
    expect(screen.getByText('1. Where should cards live?: A · Inline feed — In the feed (note: keep it small)')).toBeTruthy();
    expect(screen.getByText('2. After sending?: skipped')).toBeTruthy();
    expect(view.container.textContent).toContain('Broader clarification: Keep it short please');
    expect(screen.queryByRole('button', { name: 'Sending answers…' })).toBeNull();
  });

  it('derives the sent view from a matching persisted reply on reload', () => {
    render(OpenUIBlock, {
      source: grillSource,
      closed: true,
      reply: 'Grill answers: Round 1\n1b\n2a — leave it visible\nAlso: done'
    });
    expect(screen.getByText('Answers sent to the agent')).toBeTruthy();
    expect(screen.getByText('2/2 sent')).toBeTruthy();
    expect(screen.getByText('1. Where should cards live?: B · Composer — Bottom')).toBeTruthy();
    expect(screen.getByText('2. After sending?: A · Collapse (note: leave it visible)')).toBeTruthy();
    expect(screen.queryByLabelText('Custom answer')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Send all answers' })).toBeNull();
  });

  it('reopens the wizard with an inline error and retries after a failed send', async () => {
    const onaction = vi
      .fn()
      .mockRejectedValueOnce(new Error('Network down'))
      .mockResolvedValueOnce({ ok: false, message: 'Try again' })
      .mockResolvedValue({ ok: true });
    render(OpenUIBlock, { source: grillSource, closed: true, onaction });
    await fireEvent.input(screen.getByLabelText('Custom answer'), { target: { value: 'Use a dropdown' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send answer' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), { target: { value: 'Keep it short' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));

    expect((await screen.findByRole('alert')).textContent).toBe('Network down');
    expect(screen.getByLabelText('Anything else to clarify?')).toBeTruthy();
    const expectedPrompt = 'Grill answers: Round 1\n1: Use a dropdown\n2 skipped\nAlso: Keep it short';
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers again' }));
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('Try again'));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers again' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Sending answers…' }).hasAttribute('disabled')).toBe(true)
    );
    expect(screen.queryByRole('alert')).toBeNull();
    expect(onaction).toHaveBeenCalledTimes(3);
    expect(onaction.mock.calls.map((call) => call[0])).toEqual([
      expectedPrompt,
      expectedPrompt,
      expectedPrompt
    ]);
  });

  it('returns an explicit error when actions are not connected', async () => {
    render(OpenUIBlock, { source: grillSource, closed: true });
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Actions are not connected here.');
  });

  it('uses the generic error when a send throws without a message', async () => {
    const onaction = vi.fn().mockRejectedValueOnce({});
    render(OpenUIBlock, { source: grillSource, closed: true, onaction });
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Could not send answers.');
  });

  it('keeps full-form prompts for Issue context including option notes', async () => {
    const onaction = vi.fn().mockResolvedValue({ ok: true });
    const context = new Map([[ISSUE_CONTEXT, { ...issueContextDefaults() }]]);
    render(OpenUIBlock, {
      props: { source: grillSource, closed: true, onaction },
      context
    });
    await fireEvent.click(screen.getByRole('button', { name: /Inline feed/ }));
    await fireEvent.input(screen.getByLabelText('Answer note'), { target: { value: 'keep it small' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), {
      target: { value: 'Keep it short please' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(onaction).toHaveBeenCalledTimes(1));
    expect(onaction.mock.calls[0]?.[0]).toBe(
      [
        'Grill answers: Round 1',
        '1. Where should cards live?: A · Inline feed — In the feed (note: keep it small)',
        '2. After sending?: skipped',
        'Broader clarification: Keep it short please'
      ].join('\n')
    );
  });

  it('shows the saved status row for an Issue whose saved text contains the answers marker', () => {
    const grillAnswered = vi.fn((title: string, count: number) => title === 'Round 1' && count === 2);
    const context = new Map([[ISSUE_CONTEXT, { ...issueContextDefaults(), grillAnswered }]]);
    render(OpenUIBlock, {
      props: { source: grillSource, closed: true },
      context
    });
    expect(screen.getByText('Answers saved to the issue')).toBeTruthy();
    expect(screen.getByText('2/2 saved')).toBeTruthy();
    expect(screen.queryByText('Answers sent to the agent')).toBeNull();
    expect(screen.queryByLabelText('Custom answer')).toBeNull();
    expect(grillAnswered).toHaveBeenCalledWith('Round 1', 2);
  });

  it('derives Issue saved status from the full marker and hides the question list', () => {
    const saved =
      '## Answers\n\nGrill: Round 1 (2 questions)\n1. Where should cards live?:\n  A · Inline feed — In the feed\n2. After sending?:\n  skipped\n';
    const context = new Map([
      [
        ISSUE_CONTEXT,
        {
          ...issueContextDefaults(),
          grillAnswered: (title: string, count: number) => hasGrillAnswers(saved, title, count)
        }
      ]
    ]);
    render(OpenUIBlock, {
      props: { source: grillSource, closed: true },
      context
    });
    expect(screen.getByText('Answers saved to the issue')).toBeTruthy();
    expect(screen.getByText('2/2 saved')).toBeTruthy();
    expect(screen.queryByText('Where should cards live?')).toBeNull();
    expect(screen.queryByText('Inline feed')).toBeNull();
    expect(screen.queryByLabelText('Custom answer')).toBeNull();
  });

  it('opens the Issue wizard for a legacy count-less marker', () => {
    const legacy = '## Answers\n\nGrill: Round 1\n1. Where should cards live?:\n  A · Inline feed\n';
    const context = new Map([
      [
        ISSUE_CONTEXT,
        {
          ...issueContextDefaults(),
          grillAnswered: (title: string, count: number) => hasGrillAnswers(legacy, title, count)
        }
      ]
    ]);
    render(OpenUIBlock, {
      props: { source: grillSource, closed: true },
      context
    });
    expect(screen.getByText('Question 1 of 2')).toBeTruthy();
    expect(screen.queryByText('Answers saved to the issue')).toBeNull();
    expect(screen.queryByText('2/2 saved')).toBeNull();
  });
});

describe('OpenUIBlock direct rendering and fallbacks', () => {
  it('renders blocks directly without generic OPENUI header or raw controls', () => {
    const view = render(OpenUIBlock, { source: metricSource, closed: true });
    expect(view.queryByText('OPENUI')).toBeNull();
    expect(view.queryByRole('button', { name: 'Raw' })).toBeNull();
    expect(view.queryByRole('button', { name: 'Rendered' })).toBeNull();
    expect(view.queryByRole('button', { name: 'Copy raw' })).toBeNull();
    expect(view.queryByTestId('openui-raw')).toBeNull();
    expect(view.getByTestId('openui-block').className).not.toContain('rounded-2xl');
    expect(screen.getByText('42%')).toBeTruthy();
  });

  it('falls back to raw source when a closed block is malformed or incomplete', () => {
    const source = 'root = MetricGrid([{label: "Broken", value: "1"';
    const view = render(OpenUIBlock, { source, closed: true });
    const raw = view.getByTestId('openui-raw');
    expect(raw.getAttribute('aria-label')).toBe('Raw OpenUI source');
    expect(raw.textContent).toContain(source);
    expect(view.queryByText('Raw view')).toBeNull();
  });

  it('falls back to raw source for an unknown component without throwing', () => {
    const source = 'root = UnknownWidget("nope")';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
    expect(view.queryByText('OPENUI')).toBeNull();
  });

  it('shows a shimmer while streaming before a parseable root exists', () => {
    const view = render(OpenUIBlock, { source: 'root = ', closed: false });
    expect(view.getByTestId('openui-streaming')).toBeTruthy();
    expect(view.getByTestId('openui-streaming').textContent).toContain('Streaming OpenUI block');
    expect(view.queryByText('OPENUI')).toBeNull();
  });

  it('progressively renders a valid streaming block without chrome', () => {
    render(OpenUIBlock, { source: metricSource, closed: false });
    expect(screen.getByText('42%')).toBeTruthy();
    expect(screen.queryByText('streaming')).toBeNull();
    expect(screen.queryByText('OPENUI')).toBeNull();
  });
});

describe('issue library components', () => {
  const issue = { library: issueLibrary, parse: parseIssueOpenUI };

  it('keeps issue-only components out of the general library', () => {
    const source = 'root = CodeDiff([{path: "a.ts", before: "a", after: "b"}])';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
  });

  it('renders CodeDiff as read-only proposed changes with highlighted add/delete lines', () => {
    const source =
      'root = CodeDiff([{path: "web/src/lib/issues.ts", language: "ts", before: "const status = \'open\';", after: "const status = \'accepted\';"}])';
    const view = render(OpenUIBlock, { source, closed: true, ...issue });
    expect(view.getByText('Proposed changes')).toBeTruthy();
    expect(view.getByText('web/src/lib/issues.ts')).toBeTruthy();
    expect(view.getByText('ts')).toBeTruthy();
    expect(view.queryByText(/Apply/i)).toBeNull();
    const rows = view.container.querySelectorAll('[data-diff-line]');
    expect(rows.length).toBeGreaterThan(0);
    expect([...rows].some((row) => row.classList.contains('diff-del'))).toBe(true);
    expect([...rows].some((row) => row.classList.contains('diff-add'))).toBe(true);
  });

  it('supports unified diffs in CodeDiff', () => {
    const unified = 'root = CodeDiff([{path: "a.ts", diff: "@@ -1 +1 @@\\n-old\\n+new"}])';
    const view = render(OpenUIBlock, { source: unified, closed: true, ...issue });
    expect(view.container.querySelectorAll('[data-diff-line]').length).toBeGreaterThanOrEqual(3);
  });

  it('falls back to raw source for empty CodeDiff data', () => {
    const source = 'root = CodeDiff([])';
    const view = render(OpenUIBlock, { source, closed: true, ...issue });
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
  });

  it('falls back to raw source for incomplete CodeDiff data', () => {
    const source = 'root = CodeDiff([{path: "a.ts"}])';
    const view = render(OpenUIBlock, { source, closed: true, ...issue });
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
  });

  it('renders Board inline error instead of an iframe without an active project', () => {
    const source = 'root = Board("session-sidebar", "01-phone-session")';
    const view = render(OpenUIBlock, { source, closed: true, ...issue });
    expect(view.getByTestId('wickslate-board')).toBeTruthy();
    expect(view.getByTestId('wickslate-board-error').textContent).toContain('No active project');
    expect(view.queryByTestId('wickslate-board-iframe')).toBeNull();
  });
});
