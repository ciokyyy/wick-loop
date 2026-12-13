import { describe, expect, it } from 'vitest';
import css from '../app.css?raw';

const theme = css.slice(css.indexOf('@theme inline'), css.indexOf(':root'));
const root = css.slice(css.indexOf(':root'), css.indexOf('@layer base'));

const aliases = [...theme.matchAll(/--color-([a-z0-9-]+):\s*var\((--[a-z0-9-]+)\)/g)].map((m) => [m[1], m[2]] as const);
const defined = new Set([...root.matchAll(/(--[a-z0-9-]+):/g)].map((m) => m[1]));

const rule = (selector: string) =>
  [...css.matchAll(new RegExp(`${selector}\\s*\\{([^}]*)\\}`, 'g'))].map((m) => m[1]).join('\n');

describe('design tokens', () => {
  it('gives every colour utility a value, or the utility emits nothing', () => {
    expect(aliases.length).toBeGreaterThan(20);
    expect(aliases.filter(([, token]) => !defined.has(token))).toEqual([]);
  });

  it('keeps a strong hairline for controls apart from the structural one', () => {
    expect(defined.has('--border-strong')).toBe(true);
    expect(aliases).toContainEqual(['border-strong', '--border-strong']);
  });

  it('defines the card and popover elevation', () => {
    expect(theme).toMatch(/--shadow-card:\s*\S/);
    expect(theme).toMatch(/--shadow-popover:\s*\S/);
  });

  it('disables a primary button without fading brand into secondary grey', () => {
    const disabled = rule('\\.btn-pri:disabled');
    expect(disabled).toMatch(/background: var\(--surface-1\)/);
    expect(disabled).toMatch(/color: var\(--fg-4\)/);
  });

  it('sets tabular figures on chrome and gives prose its proportional ones back', () => {
    expect(rule('body')).toMatch(/font-variant-numeric:\s*tabular-nums/);
    expect(rule('\\.md')).toMatch(/font-variant-numeric:\s*normal/);
  });
});
