import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Brand from './Brand.svelte';

describe('Brand', () => {
  it('renders svg without duplicate fallback letters', () => {
    const { container } = render(Brand, { id: 'deepseek' });
    expect(container.querySelectorAll('svg').length).toBe(1);
    expect(container.querySelectorAll('span span').length).toBe(0);
  });

  it('renders one fallback initial, never doubled letters', () => {
    const { container } = render(Brand, { id: 'unknown-provider' });
    expect(container.textContent?.trim().length).toBe(1);
    expect(container.textContent?.trim().toLowerCase()).toBe('u');
    expect(container.querySelectorAll('span span').length).toBe(1);
  });
});
