import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import ProjectSwitcher from './ProjectSwitcher.svelte';

const projects = [
  { id: 'a', name: 'alpha', root: '/a', tools: [] },
  { id: 'b', name: 'beta', root: '/b', tools: [] }
];

const setup = () =>
  render(ProjectSwitcher, {
    projects,
    projectId: 'a',
    onselectproject: vi.fn(),
    onnewproject: vi.fn()
  });

it('dims the page behind the picker and closes on backdrop click and Escape', async () => {
  setup();
  const trigger = screen.getByRole('combobox');
  await fireEvent.click(trigger);
  const backdrop = screen.getByRole('button', { name: 'Close project picker' });
  expect(backdrop.className).toContain('fixed');
  expect(backdrop.className).toContain('inset-0');
  expect(backdrop.parentElement).toBe(document.body);
  await fireEvent.click(backdrop);
  expect(trigger.getAttribute('aria-expanded')).toBe('false');
  await fireEvent.click(trigger);
  expect(screen.getByRole('button', { name: 'Close project picker' })).toBeTruthy();
  await fireEvent.keyDown(window, { key: 'Escape' });
  expect(trigger.getAttribute('aria-expanded')).toBe('false');
});
