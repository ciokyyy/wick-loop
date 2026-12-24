import { afterEach, expect, it, vi } from 'vitest';
import { pushOverlay } from './overlayStack.svelte';

const workers: Array<() => void> = [];
function track(close: () => void, opts?: Parameters<typeof pushOverlay>[1]) {
  const done = pushOverlay(close, opts);
  workers.push(done);
  return done;
}

afterEach(() => {
  while (workers.length) workers.pop()!();
  document.body.innerHTML = '';
});

it('closes every open overlay when a new top-level overlay opens', () => {
  const first = vi.fn();
  const second = vi.fn();
  track(first);
  track(second);
  expect(first).toHaveBeenCalledTimes(1);
  expect(second).not.toHaveBeenCalled();
});

it('keeps the parent open for a nested overlay and Escape closes only the top', () => {
  const parent = vi.fn();
  const child = vi.fn();
  track(parent);
  const done = track(child, { nested: true });
  expect(parent).not.toHaveBeenCalled();
  window.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  expect(child).toHaveBeenCalledTimes(1);
  expect(parent).not.toHaveBeenCalled();
  done();
  window.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  expect(parent).toHaveBeenCalledTimes(1);
});

it('dismisses on a pointerdown outside the registered root but not inside it', () => {
  const close = vi.fn();
  const root = document.createElement('div');
  const inside = document.createElement('span');
  root.appendChild(inside);
  document.body.appendChild(root);
  track(close, { root: () => root });
  root.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true }));
  expect(close).not.toHaveBeenCalled();
  document.body.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true }));
  expect(close).toHaveBeenCalledTimes(1);
});

it('ignores pointerdown on the registered trigger but not other expanded toggles', () => {
  const close = vi.fn();
  const root = document.createElement('div');
  document.body.appendChild(root);
  const trigger = document.createElement('button');
  document.body.appendChild(trigger);
  const other = document.createElement('button');
  other.setAttribute('aria-expanded', 'true');
  document.body.appendChild(other);
  track(close, { root: () => root, trigger: () => trigger });
  trigger.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true }));
  expect(close).not.toHaveBeenCalled();
  other.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true }));
  expect(close).toHaveBeenCalledTimes(1);
});
