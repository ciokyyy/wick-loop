import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown';

describe('markdown', () => {
  it('renders markdown and inline code', () => {
    expect(renderMarkdown('**bold** and `code`')).toContain('<strong>bold</strong>');
    expect(renderMarkdown('**bold** and `code`')).toContain('<code>code</code>');
  });

  it('strips event handlers from raw HTML', () => {
    expect(renderMarkdown('<img src=x onerror="alert(1)">')).not.toContain('onerror');
  });
});

describe('tables', () => {
  it('wraps every table in the scrolling frame', () => {
    const html = renderMarkdown('| a | b |\n| - | - |\n| 1 | 2 |');
    expect(html).toContain('<div class="md-table"><table>');
    expect(html).toContain('</table></div>');
  });
});

describe('fenced code', () => {
  it('wraps a fenced block with a language label and a copy control', () => {
    const html = renderMarkdown('```ts\nconst a = 1;\n```');
    expect(html).toContain('class="md-code"');
    expect(html).toContain('data-copy-code');
    expect(html).toContain('md-code-lang">ts<');
    expect(html).toContain('<span class="tk-kw">const</span> a = <span class="tk-num">1</span>;');
    expect(html).toContain('<span class="copy-label">Copy</span>');
  });

  it('paints a json fence with its own highlighter', () => {
    const html = renderMarkdown('```json\n{"a": 1}\n```');
    expect(html).toContain('tk-key');
  });
});

