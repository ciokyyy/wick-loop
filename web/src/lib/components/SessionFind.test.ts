import { fireEvent, render } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { FeedItem } from '$lib/feed';
import SessionFind from './SessionFind.svelte';

const items = [
  { id: 'u1', kind: 'user', text: 'First prompt' },
  { id: 'a1', kind: 'assistant', text: 'An answer about caching' },
  { id: 'u2', kind: 'user', text: 'Second prompt' }
] as FeedItem[];

const setup = () => {
  const onselect = vi.fn();
  const onclose = vi.fn();
  const view = render(SessionFind, { items, onselect, onclose });
  return { view, onselect, onclose, field: view.getByRole('textbox') as HTMLInputElement };
};

describe('SessionFind', () => {
  it('lists the prompt turns and jumps to the clicked one', async () => {
    const { view, onselect } = setup();
    expect(view.getByText('2 prompts')).toBeTruthy();
    await view.getByRole('button', { name: /Prompt 2/ }).click();
    expect(onselect).toHaveBeenCalledWith('u2');
  });

  it('filters matches and cycles them with Enter and Shift+Enter', async () => {
    const { view, onselect, field } = setup();
    await fireEvent.input(field, { target: { value: 'prompt' } });
    expect(view.getAllByTestId('find-hit')).toHaveLength(2);

    await fireEvent.keyDown(field, { key: 'Enter' });
    expect(onselect).toHaveBeenLastCalledWith('u1');
    await fireEvent.keyDown(field, { key: 'Enter' });
    expect(onselect).toHaveBeenLastCalledWith('u2');
    await fireEvent.keyDown(field, { key: 'Enter', shiftKey: true });
    expect(onselect).toHaveBeenLastCalledWith('u1');
  });

  it('says so when nothing matches', async () => {
    const { field, view } = setup();
    await fireEvent.input(field, { target: { value: 'zebra' } });
    expect(view.getByText(/No matches/)).toBeTruthy();
    expect(view.queryAllByTestId('find-hit')).toHaveLength(0);
  });

  it('closes on Escape', async () => {
    const { onclose, field } = setup();
    await fireEvent.keyDown(field, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('closes on an outside pointerdown but not inside the panel', async () => {
    const { onclose, view } = setup();
    await fireEvent.pointerDown(view.getByTestId('session-find'));
    expect(onclose).not.toHaveBeenCalled();
    await fireEvent.pointerDown(document.body);
    expect(onclose).toHaveBeenCalledTimes(1);
  });
});
