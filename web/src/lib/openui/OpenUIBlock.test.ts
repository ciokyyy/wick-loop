import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from '@ui-sdk/svelte/toast';
import OpenUIBlock from './OpenUIBlock.svelte';
import { splitOpenUIBlocks } from './parser';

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

describe('OpenUIBlock controls and fallbacks', () => {
  it('toggles between Rendered and Raw source views', async () => {
    const view = render(OpenUIBlock, { source: metricSource, closed: true });
    expect(view.queryByTestId('openui-raw')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Raw' }));
    const raw = view.getByTestId('openui-raw');
    expect(raw.textContent).toContain(metricSource);
    expect(raw.textContent).toContain('Raw view');
    await fireEvent.click(screen.getByRole('button', { name: 'Rendered' }));
    expect(view.queryByTestId('openui-raw')).toBeNull();
    expect(screen.getByText('42%')).toBeTruthy();
  });

  it('copies raw source and shows Copied toast', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const success = vi.spyOn(toast, 'success');
    render(OpenUIBlock, { source: metricSource, closed: true });
    await fireEvent.click(screen.getByRole('button', { name: 'Copy raw' }));
    expect(writeText).toHaveBeenCalledWith(metricSource);
    expect(success).toHaveBeenCalledWith('Copied');
    success.mockRestore();
  });

  it('falls back to raw source when a closed block is malformed or incomplete', () => {
    const source = 'root = MetricGrid([{label: "Broken", value: "1"';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(view.getByTestId('openui-raw')).toBeTruthy();
    expect(screen.getByText('Raw view')).toBeTruthy();
    expect(screen.getByText('Could not render structured block')).toBeTruthy();
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
  });

  it('falls back to raw source for an unknown component without throwing', () => {
    const source = 'root = UnknownWidget("nope")';
    const view = render(OpenUIBlock, { source, closed: true });
    expect(view.getByTestId('openui-raw').textContent).toContain(source);
    expect(view.container.textContent).toContain('Raw view');
  });

  it('shows a shimmer while streaming before a parseable root exists', () => {
    const view = render(OpenUIBlock, { source: 'root = ', closed: false });
    expect(view.getByTestId('openui-streaming')).toBeTruthy();
    expect(view.getByTestId('openui-streaming').textContent).toContain('Streaming OpenUI block');
  });

  it('progressively renders a valid streaming block and keeps its streaming status', () => {
    render(OpenUIBlock, { source: metricSource, closed: false });
    expect(screen.getByText('42%')).toBeTruthy();
    expect(screen.getByText('streaming')).toBeTruthy();
  });
});
