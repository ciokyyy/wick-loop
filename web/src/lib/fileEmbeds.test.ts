import { describe, expect, it } from 'vitest';
import { embedFiles } from './fileEmbeds';
import { renderMarkdown } from './markdown';

const BASE = '/api/sessions/s1/file';
const mount = (markdown: string) => {
  const root = document.createElement('div');
  root.innerHTML = renderMarkdown(markdown, BASE);
  embedFiles(root);
  return root;
};

describe('file links', () => {
  it('points a file link at the Session file route', () => {
    const html = renderMarkdown('[a](file:///work/my%20doc.json)', BASE);
    expect(html).toContain(`href="${BASE}?path=/work/my%20doc.json"`);
    expect(html).toContain('data-file="/work/my%20doc.json"');
  });

  it('drops file links when no Session route is given', () => {
    expect(renderMarkdown('[a](file:///etc/passwd)')).not.toContain('file:');
  });

  it('shows an image inline', () => {
    const img = mount('![shot](file:///work/a.png)').querySelector('img');
    expect(img?.getAttribute('src')).toBe(`${BASE}?path=/work/a.png`);
    expect(img?.getAttribute('loading')).toBe('lazy');
  });

  it('turns a file mention into an inline chip with its filetype icon and no bottom shelf', () => {
    const root = mount('[cfg](file:///work/c.json) [bin](file:///work/x.exe)');
    expect(root.querySelector('.md-files')).toBeNull();
    const links = root.querySelectorAll('a[data-file]');
    expect(links).toHaveLength(2);
    expect(links[0]?.getAttribute('target')).toBe('_blank');
    expect((links[0]?.querySelector('.md-file-icon') as HTMLElement).dataset.fileIcon).toBe('json');
    expect(links[0]?.textContent).toBe('cfg');
  });

  it('keeps file links styled in place across streaming re-renders', () => {
    const root = document.createElement('div');
    root.innerHTML = renderMarkdown('[tokens](file:///work/tokens.rs)', BASE) + renderMarkdown('[acp](file:///work/acp.rs)', BASE);
    embedFiles(root);
    embedFiles(root);
    expect(root.querySelectorAll('.md-files')).toHaveLength(0);
    expect(root.querySelectorAll('a[data-file] .md-file-icon')).toHaveLength(2);
  });
});

describe('lists', () => {
  it('keeps nested lists inside their item', () => {
    const html = renderMarkdown('- a\n  - b\n- c');
    expect(html).toContain('<ul>');
    expect(html.match(/<ul>/g)).toHaveLength(2);
  });
});
