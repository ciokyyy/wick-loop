import { render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import ScrollList from './scroll-list.svelte';

const children = createRawSnippet(() => ({
  render: () => '<p data-testid="scroll-child">List item</p>'
}));

describe('ScrollList', () => {
  it('renders a labeled region containing its children with the height cap', () => {
    render(ScrollList, { label: 'Craft apps', maxHeight: 'max-h-[260px]', children });
    const region = screen.getByRole('region', { name: 'Craft apps' });
    expect(region.className).toContain('max-h-[260px]');
    expect(region.textContent).toContain('List item');
    expect(screen.getByTestId('scroll-child')).toBeTruthy();
  });

  it('defaults to a 320px height cap', () => {
    render(ScrollList, { label: 'Items', children });
    expect(screen.getByRole('region', { name: 'Items' }).className).toContain('max-h-[320px]');
  });

  it('adds a horizontal scrollbar only when horizontal is set', () => {
    const { container } = render(ScrollList, { label: 'Table', horizontal: true, children });
    expect(container.querySelectorAll('[data-orientation="horizontal"][aria-hidden="true"]')).toHaveLength(1);
  });
});
