import { render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import ToastRegion from './toast.svelte';

function stubMobile(initial: boolean) {
  const listeners = new Set<() => void>();
  const mql = {
    matches: initial,
    media: '(max-width: 639px)',
    addEventListener: (_: string, fn: () => void) => listeners.add(fn),
    removeEventListener: (_: string, fn: () => void) => listeners.delete(fn)
  };
  vi.stubGlobal('matchMedia', (query: string) =>
    query === '(max-width: 639px)'
      ? mql
      : { matches: false, media: query, addEventListener() {}, removeEventListener() {} }
  );
  return {
    set(next: boolean) {
      mql.matches = next;
      for (const fn of listeners) fn();
    }
  };
}

const regionOf = () => document.querySelector<HTMLElement>('[data-slot="toast-region"]');

describe('app toast region placement', () => {
  it('places toasts top-center on phones', () => {
    stubMobile(true);
    render(ToastRegion);
    const region = regionOf();
    expect(region?.getAttribute('data-side')).toBe('top');
    expect(region?.getAttribute('data-align')).toBe('center');
  });

  it('keeps toasts bottom-end on desktop', () => {
    stubMobile(false);
    render(ToastRegion);
    const region = regionOf();
    expect(region?.getAttribute('data-side')).toBe('bottom');
    expect(region?.getAttribute('data-align')).toBe('end');
  });

  it('switches placement when the media query changes', async () => {
    const media = stubMobile(false);
    render(ToastRegion);
    media.set(true);
    await tick();
    const region = regionOf();
    expect(region?.getAttribute('data-side')).toBe('top');
    expect(region?.getAttribute('data-align')).toBe('center');
  });
});
