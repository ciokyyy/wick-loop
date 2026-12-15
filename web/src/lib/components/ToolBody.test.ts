import { fireEvent, render } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import ToolBody from './ToolBody.svelte';

it('does not tint a markdown list or a + line as a diff', () => {
  const view = render(ToolBody, { text: '- item\n+ plus\nplain', path: '/a/notes.md' });
  expect(view.container.querySelector('.diff-del')).toBeNull();
  expect(view.container.querySelector('.diff-add')).toBeNull();
});

it('tints the rows of a real diff', () => {
  const view = render(ToolBody, { text: '-old\n+new', path: '/a/x.rs', language: 'diff' });
  expect(view.container.querySelector('.diff-del')).toBeTruthy();
  expect(view.container.querySelector('.diff-add')).toBeTruthy();
});

it('paints no line-number gutter for a diff', () => {
  const view = render(ToolBody, { text: '@@ -1,2 +1,2 @@\n-old\n+new', path: '/a/x.rs', language: 'diff' });
  expect(view.container.querySelector('.tool-gutter')).toBeNull();
});

it('tops the body with a file label and a copy button that confirms', async () => {
  const write = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
  const view = render(ToolBody, { text: 'const a = 1;', path: '/root/src/a.ts' });
  expect(view.getByTestId('tool-body-bar').textContent).toContain('a.ts');
  await fireEvent.click(view.getByTestId('copy-output'));
  expect(write).toHaveBeenCalledWith('const a = 1;');
  expect(view.getByTestId('copy-output').textContent).toContain('\u2713');
});

it('hides its top bar inside a call row', () => {
  const view = render(ToolBody, { text: 'x', embedded: true });
  expect(view.queryByTestId('tool-body-bar')).toBeNull();
});

it('shows one deduplicated header badge instead of repeating the kind', () => {
  const pathView = render(ToolBody, { text: 'const a = 1;', path: '/root/src/a.ts', language: 'code' });
  const pathBar = pathView.getByTestId('tool-body-bar').textContent ?? '';
  expect(pathBar).toContain('a.ts');
  expect(pathBar.toLowerCase()).not.toContain('code');
  pathView.unmount();
  const langView = render(ToolBody, { text: 'const a = 1;', language: 'code' });
  const langBar = langView.getByTestId('tool-body-bar').textContent ?? '';
  expect(langBar.toLowerCase().match(/code/g)).toHaveLength(1);
});
