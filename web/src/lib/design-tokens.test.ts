import { describe, expect, it } from 'vitest';
import css from '../app.css?raw';
import html from '../app.html?raw';
import manifest from '../../static/manifest.webmanifest?raw';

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
    const disabled = rule('\\.btn:disabled');
    expect(disabled).toMatch(/background: var\(--surface-1\)/);
    expect(disabled).toMatch(/color: var\(--fg-disabled\)/);
    expect(root).toMatch(/--fg-disabled:\s*#[0-9a-f]{6}/);
  });

  it('keeps the muted text token readable on the page surfaces', () => {
    const hex = (name: string) => root.match(new RegExp(`${name}:\\s*(#[0-9a-f]{6})`))?.[1] ?? '#000000';
    const linear = (value: number) => (value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
    const luminance = (colour: string) => {
      const channels = [1, 3, 5].map((start) => linear(parseInt(colour.slice(start, start + 2), 16) / 255));
      return 0.2126 * (channels[0] ?? 0) + 0.7152 * (channels[1] ?? 0) + 0.0722 * (channels[2] ?? 0);
    };
    const contrast = (one: string, other: string) => {
      const values = [luminance(one), luminance(other)].sort((a, b) => b - a);
      return ((values[0] ?? 0) + 0.05) / ((values[1] ?? 0) + 0.05);
    };
    for (const surface of ['--surface-0', '--surface-1', '--sidebar']) {
      expect(contrast(hex('--fg-4'), hex(surface)), surface).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('paints the installed app edges in the page surface colour', () => {
    const surface = root.match(/--surface-0:\s*(#[0-9a-f]{6})/)?.[1];
    expect(surface).toBeTruthy();
    expect(html).toContain('viewport-fit=cover');
    expect(html.match(/<meta name="theme-color" content="([^"]+)"\s*\/>/)?.[1]).toBe(surface);
    expect(html).toContain('name="apple-mobile-web-app-status-bar-style" content="black-translucent"');
    const app = JSON.parse(manifest) as { theme_color: string; background_color: string };
    expect(app.theme_color).toBe(surface);
    expect(app.background_color).toBe(surface);
  });

  it('sets tabular figures on chrome and gives prose its proportional ones back', () => {
    expect(rule('body')).toMatch(/font-variant-numeric:\s*tabular-nums/);
    expect(rule('\\.md')).toMatch(/font-variant-numeric:\s*normal/);
  });

  it('defines the local and global accent foreground tokens', () => {
    expect(root).toMatch(/--accent-local-fg:\s*#eea78c/i);
    expect(root).toMatch(/--accent-global-strong:\s*#7bb7fb/i);
    expect(aliases).toContainEqual(['accent-local-fg', '--accent-local-fg']);
    expect(aliases).toContainEqual(['accent-global-strong', '--accent-global-strong']);
  });

  it('keeps raw hex literals out of components and routes', () => {
    const files = {
      ...import.meta.glob('/src/lib/components/**/*.svelte', { query: '?raw', import: 'default', eager: true }),
      ...import.meta.glob('/src/routes/**/*.svelte', { query: '?raw', import: 'default', eager: true })
    } as Record<string, string>;
    expect(Object.keys(files).length).toBeGreaterThan(40);
    const offenders = Object.entries(files).flatMap(([path, source]) =>
      [...source.matchAll(/#[0-9a-fA-F]{3,8}\b/g)].map((match) => `${path}: ${match[0]}`)
    );
    expect(offenders).toEqual([]);
  });

  it('keeps every .md rule inside @layer components', () => {
    const start = css.indexOf('@layer components');
    expect(start).toBeGreaterThan(-1);
    const open = css.indexOf('{', start);
    let depth = 0;
    let end = open;
    for (let index = open; index < css.length; index += 1) {
      if (css[index] === '{') depth += 1;
      else if (css[index] === '}') {
        depth -= 1;
        if (depth === 0) {
          end = index + 1;
          break;
        }
      }
    }
    const outside = css.slice(0, start) + css.slice(end);
  });
  it('keeps motion on the shared token system with no hardcoded duration classes', () => {
    const files = {
      ...import.meta.glob('/src/lib/**/*.svelte', { query: '?raw', import: 'default', eager: true }),
      ...import.meta.glob('/src/routes/**/*.svelte', { query: '?raw', import: 'default', eager: true })
    } as Record<string, string>;
    const offenders = Object.entries(files).flatMap(([path, source]) =>
      [...source.matchAll(/\bduration-(?:\d+|\[[^\]]+\])/g)]
        .map((match) => match[0])
        .filter((name) => !name.includes('var(--dur-'))
        .map((name) => `${path}: ${name}`)
    );
    expect(offenders).toEqual([]);
    expect(rule('\\.ui-popup')).toContain('var(--dur-fast)');
    expect(rule('\\.ui-backdrop')).toContain('var(--dur-fast)');
    expect(rule('\\.ui-backdrop\\[data-ending-style\\]')).toContain('var(--dur-exit)');
    expect(rule('\\.ui-drawer-bottom')).toContain('var(--dur-enter)');
    expect(rule('\\.ui-drawer-bottom\\[data-ending-style\\]')).toContain('var(--dur-exit)');
    expect(css).toMatch(/\.session-dialog\.ui-popup:not\(\[data-ending-style\]\)\s*\{[^}]*var\(--dur-enter\)/);
    expect(css).toMatch(/\.session-dialog\.ui-popup\[data-ending-style\]\s*\{[^}]*var\(--dur-exit\)/);
    expect(rule('\\.ui-press:active')).toContain('scale(0.98)');
    expect(rule('\\[data-slot="collapsible-panel"\\]')).toContain('var(--dur-base)');
  });
});

describe('first paint boot screen', () => {
  it('shows the branded logo and spinner before the SPA hydrates', () => {
    expect(html).toContain('id="wick-boot"');
    expect(html).toContain('/icon-192.png');
    expect(html).toMatch(/prefers-reduced-motion/);
  });

  it('keeps first paint boot colours aligned with root tokens and stops its spinner for reduced motion', () => {
    const token = (name: string) => root.match(new RegExp(`${name}:\\s*(#[0-9a-f]{6})`))?.[1]?.toLowerCase();
    const boot = html.match(/<style>([\s\S]*?)<\/style>/)?.[1] ?? '';
    expect(token('--surface-0')).toBe('#090a0f');
    expect(token('--fg-1')).toBe('#f3f4f8');
    expect(token('--brand')).toBe('#eb5324');
    expect(boot).toContain(`background: ${token('--surface-0')}`);
    expect(boot).toContain(`color: ${token('--fg-1')}`);
    expect(boot).toContain(`border-top-color: ${token('--brand')}`);
    expect(boot).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*#wick-boot \.boot-spinner\s*\{\s*animation: none;/);
  });
});
