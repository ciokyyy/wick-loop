import { render } from '@testing-library/svelte';
import { expect, it } from 'vitest';
import type { ToolRun } from '$lib/toolRuns';
import WorkFold from './WorkFold.svelte';

const run = (name: string, input: object, extra: Partial<ToolRun> = {}): ToolRun => ({
  name, input: JSON.stringify(input), output: '', status: 'running', elapsedMs: 0, ...extra
});

it('wraps a long live line instead of cutting it, whatever the tool', () => {
  const command = 'cargo test --workspace -- --nocapture '.repeat(8);
  const view = render(WorkFold, { runs: [run('bash', { command })], live: true, open: false, ontoggle: () => {} });
  const line = view.getByTestId('live-line');
  expect(line.textContent).toContain('cargo test');
  expect(line.querySelector('.truncate')).toBeNull();
});

it('keeps the header on screen while the opened rows scroll past', () => {
  const runs = [run('execute', { code: '# Reading' }, { status: 'completed' })];
  const closed = render(WorkFold, { runs, live: false, open: false, ontoggle: () => {} });
  expect(closed.getByTestId('work-fold').className).not.toContain('sticky');
  closed.unmount();
  const open = render(WorkFold, { runs, live: false, open: true, ontoggle: () => {} });
  expect(open.getByTestId('work-fold').className).toContain('sticky');
});

it('rings the live core dot with a radar pulse', () => {
  const view = render(WorkFold, { runs: [run('bash', { command: 'ls' })], live: true, open: false, ontoggle: () => {} });
  const line = view.getByTestId('live-line');
  expect(line.querySelector('[data-testid="live-core"]')).toBeTruthy();
  expect(line.querySelector('.radar-ring')).toBeTruthy();
});

it('does not repeat the running step inside its own open list', () => {
  const runs = [
    run('read', { path: 'src/a.ts' }, { status: 'completed', elapsedMs: 40 }),
    run('bash', { command: 'cargo test --workspace' }, { output: 'running' })
  ];
  const view = render(WorkFold, { runs, live: true, open: true, ontoggle: () => {} });
  expect(view.getByTestId('live-line').textContent).toContain('cargo test');
  expect(view.getByTestId('tool-feed').textContent).not.toContain('cargo test');
});

it('renders a single duration summary without a duplicate tools line', () => {
  const runs = [run('read', { path: 'src/a.ts' }, { status: 'completed', elapsedMs: 1200 })];
  const view = render(WorkFold, { runs, live: false, open: false, ontoggle: () => {} });
  const text = view.getByTestId('work-fold').textContent ?? '';
  expect(text).toContain('Worked for 1s · 1 call');
  expect(text).not.toContain('tools');
  expect(text.match(/Worked for/g)).toHaveLength(1);
});
