import { afterEach, describe, expect, it, vi } from 'vitest';
import { applyWickStyles, WICK_BLOCKS_STYLES, WICK_STYLES } from './styles';

afterEach(() => {
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

describe('applyWickStyles fallback', () => {
  it('adds deduped style tags when adoptedStyleSheets assignment throws', () => {
    const host = document.createElement('div');
    document.body.append(host);
    const root = host.attachShadow({ mode: 'open' });
    Object.defineProperty(root, 'adoptedStyleSheets', {
      configurable: true,
      get: () => [],
      set: () => {
        throw new TypeError('adoptedStyleSheets unavailable');
      }
    });
    applyWickStyles(root);
    applyWickStyles(root);
    const styles = root.querySelectorAll('style[data-wick-style]');
    expect(styles).toHaveLength(2);
    expect(root.querySelector('style[data-wick-style="wick-styles"]')?.textContent).toBe(WICK_STYLES);
    expect(root.querySelector('style[data-wick-style="wick-blocks"]')?.textContent).toBe(WICK_BLOCKS_STYLES);
  });
});
