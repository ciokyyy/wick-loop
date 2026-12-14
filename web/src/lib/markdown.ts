import DOMPurify from 'dompurify';
import { marked } from 'marked';

marked.setOptions({ gfm: true, breaks: true });

const FENCE = /<pre><code([^>]*)>([\s\S]*?)<\/code><\/pre>/g;

/**
 * `fileBase` is the daemon's file route for the Session (`/api/sessions/<id>/file`): a `file://`
 * link or image in the answer is pointed at it, and keeps the original path in `data-file` for
 * `fileEmbeds`. Without it `file:` URLs stay as the sanitiser leaves them: dropped.
 */
export function renderMarkdown(value: string, fileBase = ''): string {
  let html = marked.parse(value ?? '', { async: false }) as string;
  if (fileBase) {
    html = html.replace(
      /\b(href|src)="file:\/\/([^"]*)"/g,
      (_all, attr: string, path: string) => `${attr}="${fileBase}?path=${path}" data-file="${path}"`
    );
  }
  return DOMPurify.sanitize(html, { USE_PROFILES: { html: true } })
    .replaceAll('<table>', '<div class="md-table"><table>')
    .replaceAll('</table>', '</table></div>')
    .replace(FENCE, (_all, attrs: string, code: string) => {
      const raw = /class="language-([^"]+)"/.exec(attrs)?.[1] ?? '';
      const lang = raw.replace(/[^\w+#.-]/g, '');
      const label = lang ? `<span class="md-code-lang">${lang}</span>` : '<span></span>';
      return `<div class="md-code"><div class="md-code-bar">${label}<button type="button" class="md-code-copy" data-copy-code aria-label="Copy code">Copy</button></div><pre><code${attrs}>${code}</code></pre></div>`;
    });
}
