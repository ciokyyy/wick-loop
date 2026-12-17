import { fireEvent, render } from '@testing-library/svelte';
import { expect, it } from 'vitest';
import type { ToolRun } from '$lib/toolRuns';
import WorkFold from './WorkFold.svelte';

const run = (name: string, input: object, extra: Partial<ToolRun> = {}): ToolRun => ({
  name, input: JSON.stringify(input), output: '', status: 'running', elapsedMs: 0, ...extra
});

it('keeps the long live command in the active tool row and the footer compact', () => {
  const command = 'cargo test --workspace -- --nocapture '.repeat(8);
  const view = render(WorkFold, { runs: [run('bash', { command })], live: true, open: false, ontoggle: () => {} });
  const line = view.getByTestId('live-line');
  const feed = view.getByTestId('tool-feed');
  expect(feed.textContent).toContain('cargo test');
  expect(line.textContent).toContain('Working');
  expect(line.textContent).not.toContain('cargo test');
  expect(line.querySelector('.truncate')).toBeTruthy();
  expect(line.querySelector('.live-shimmer')).toBeNull();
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

it('keeps earlier rows above the live trigger and renders the running call clickable', async () => {
  const runs = [
    run('read', { path: 'src/a.ts' }, { status: 'completed', elapsedMs: 40 }),
    run('bash', { command: 'cargo test --workspace' }, { output: 'running output' })
  ];
  const view = render(WorkFold, { runs, live: true, open: true, ontoggle: () => {} });
  const line = view.getByTestId('live-line');
  expect(line.textContent).toContain('Working');
  expect(line.textContent).not.toContain('cargo test');
  const feeds = view.getAllByTestId('tool-feed');
  expect(feeds).toHaveLength(2);
  const active = feeds.at(-1)!;
  expect(active.textContent).toContain('cargo test');
  expect(active.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const earlier = feeds[0]!;
  expect(earlier.compareDocumentPosition(active) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const toggle = active.querySelector('button')!;
  await fireEvent.click(toggle);
  const box = active.querySelector('.expanded-box');
  expect(box).toBeTruthy();
  expect(box!.textContent ?? '').toContain('running output');
});

it('renders a single duration summary without a duplicate tools line', () => {
  const runs = [run('read', { path: 'src/a.ts' }, { status: 'completed', elapsedMs: 1200 })];
  const view = render(WorkFold, { runs, live: false, open: false, ontoggle: () => {} });
  const text = view.getByTestId('work-fold').textContent ?? '';
  expect(text).toContain('Worked for 1s · 1 call');
  expect(text).not.toContain('tools');
  expect(text.match(/Worked for/g)).toHaveLength(1);
});

it('renders flush full-width rows with no rail or preview verb badge', () => {
  const runs = [run('execute', { code: '# Inspect archive\nimport tools' }, { status: 'completed', elapsedMs: 3000 })];
  const view = render(WorkFold, { runs, live: false, open: true, ontoggle: () => {} });
  const trigger = view.getByTestId('work-fold');
  expect(trigger.querySelector('[data-tool-icon]')).toBeNull();
  expect(trigger.textContent).not.toContain('EXEC');
  expect(view.container.querySelectorAll('.border-l').length).toBe(0);
});
