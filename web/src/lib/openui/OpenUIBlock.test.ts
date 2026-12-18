import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import OpenUIBlock from './OpenUIBlock.svelte';
import { splitOpenUIBlocks } from './parser';
import { issueLibrary, parseIssueOpenUI } from './issueLibrary';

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

describe('OpenUIBlock component rendering', () => {
  it('renders MetricGrid cards with labels, values and delta pill tones', () => {
    const view = render(OpenUIBlock, { source: metricSource, closed: true });
    expect(screen.getByText('Saved')).toBeTruthy();
    expect(screen.getByText('42%')).toBeTruthy();
    expect(screen.getByText('$0.12')).toBeTruthy();
    expect(screen.getByText('-8%').className).toContain('text-[#FFB37A]');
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

  it('advances through custom and skipped answers, adds broader clarification and sends all answers once', async () => {
    const onaction = vi.fn();
    render(OpenUIBlock, { source: grillSource, closed: true, onaction });
    await fireEvent.input(screen.getByLabelText('Custom answer'), { target: { value: 'Use a dropdown' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send answer' }));
    expect(screen.getByText('Question 2 of 2')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Skip' }));

    const textarea = screen.getByLabelText('Anything else to clarify?');
    await fireEvent.input(textarea, { target: { value: 'Keep it short please' } });
    expect(onaction).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    expect(onaction).toHaveBeenCalledTimes(1);
    const prompt = onaction.mock.calls[0]?.[0] as string;
    expect(prompt).toContain('1. Where should cards live?: custom answer — Use a dropdown');
    expect(prompt).toContain('2. After sending?: skipped');
    expect(prompt).toContain('Broader clarification: Keep it short please');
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
