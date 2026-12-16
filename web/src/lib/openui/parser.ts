type Segment =
  | { kind: 'markdown'; text: string }
  | { kind: 'openui'; source: string; closed: boolean };

const OPENUI_OPEN = /^\s*`{3,}\s*openui\s*$/i;
const OPENUI_CLOSE = /^\s*`{3,}\s*$/;
const FENCE_OPEN = /^\s*(`{3,}|~{3,})/;
const FENCE_CLOSE = /^\s*(`{3,}|~{3,})\s*$/;

export function splitOpenUIBlocks(text: string): Segment[] {
  const lines = text.split('\n');
  const out: Segment[] = [];
  let markdown: string[] = [];

  const flushMarkdown = () => {
    if (markdown.length === 0) return;
    const joined = markdown.join('\n');
    markdown = [];
    if (joined.trim().length > 0) out.push({ kind: 'markdown', text: joined });
  };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    if (OPENUI_OPEN.test(line)) {
      flushMarkdown();
      i += 1;
      const source: string[] = [];
      let closed = false;
      while (i < lines.length) {
        if (OPENUI_CLOSE.test(lines[i])) {
          closed = true;
          i += 1;
          break;
        }
        source.push(lines[i]);
        i += 1;
      }
      out.push({ kind: 'openui', source: source.join('\n'), closed });
      continue;
    }

    const fence = line.match(FENCE_OPEN);
    if (fence) {
      const marker = fence[1];
      const char = marker[0];
      markdown.push(line);
      i += 1;
      while (i < lines.length) {
        markdown.push(lines[i]);
        const close = lines[i].match(FENCE_CLOSE);
        const done = !!close && close[1][0] === char && close[1].length >= marker.length;
        i += 1;
        if (done) break;
      }
      continue;
    }

    markdown.push(line);
    i += 1;
  }

  flushMarkdown();
  if (out.length === 0) out.push({ kind: 'markdown', text });
  return out;
}
