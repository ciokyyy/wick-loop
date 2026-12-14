import DOMPurify from 'dompurify';
import { marked } from 'marked';
import { highlightCode, highlightDiff, highlightJson, highlightShell } from './highlight';

marked.setOptions({ gfm: true, breaks: true });

const FENCE = /<pre><code([^>]*)>([\s\S]*?)<\/code><\/pre>/g;
const ENTITIES: Record<string, string> = { '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'", '&amp;': '&' };
const PAINTERS: Record<string, (line: string) => { text: string; cls?: string }[]> = {
  json: highlightJson,
  diff: highlightDiff,
  bash: highlightShell,
  sh: highlightShell,
  shell: highlightShell
};

function unescapeHtml(text: string): string {
  return text.replace(/&(lt|gt|quot|#39|amp);/g, (all) => ENTITIES[all] ?? all);
}

function escapeHtml(text: string): string {
  return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

function paint(code: string, lang: string): string {
  const paintLine = PAINTERS[lang] ?? highlightCode;
  return unescapeHtml(code)
    .split('\n')
    .map((line) =>
      paintLine(line)
        .map((seg) => (seg.cls ? `<span class="${seg.cls}">${escapeHtml(seg.text)}</span>` : escapeHtml(seg.text)))
        .join('')
    )
    .join('\n');
}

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
      return `<div class="md-code"><div class="md-code-bar">${label}<button type="button" class="md-code-copy" data-copy-code aria-label="Copy code"><span class="copy-label">Copy</span></button></div><pre><code${attrs}>${paint(code, lang)}</code></pre></div>`;
    });
}
