export type OpenUIBlockSegment =
  | { kind: 'markdown'; source: string; closed: true; start: number; end: number }
  | { kind: 'openui'; source: string; closed: boolean; start: number; end: number }
  | { kind: 'notify'; source: string; closed: boolean; start: number; end: number };

export type Segment =
  | { kind: 'markdown'; text: string }
  | { kind: 'openui'; source: string; closed: boolean };

const OPENUI_OPEN = /^\s*`{3,}\s*openui\s*$/i;
const OPENUI_CLOSE = /^\s*`{3,}\s*$/;
const FENCE_OPEN = /^\s*(`{3,}|~{3,})/;
const FENCE_CLOSE = /^\s*(`{3,}|~{3,})\s*$/;
const NOTIFY_ROOT = /^root\s*=\s*Notify\s*\(/;

const isNotifySource = (source: string) => {
  const first = source.split('\n').map((line) => line.trim()).find((line) => line.length > 0) ?? '';
  return NOTIFY_ROOT.test(first);
};

export function scanOpenUIBlocks(text: string): OpenUIBlockSegment[] {
  const lines = text.split('\n');
  const starts: number[] = [];
  let offset = 0;
  for (const line of lines) {
    starts.push(offset);
    offset += line.length + 1;
  }
  const out: OpenUIBlockSegment[] = [];
  let markdown: { line: string; index: number }[] = [];

  const flushMarkdown = () => {
    if (markdown.length === 0) return;
    const linesInChunk = markdown;
    markdown = [];
    const joined = linesInChunk.map((entry) => entry.line).join('\n');
    if (joined.trim().length === 0) return;
    const start = starts[linesInChunk[0].index];
    const last = linesInChunk[linesInChunk.length - 1].index;
    const end = starts[last] + lines[last].length;
    out.push({ kind: 'markdown', source: joined, closed: true, start, end });
  };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    if (OPENUI_OPEN.test(line)) {
      flushMarkdown();
      const openLine = i;
      i += 1;
      const sourceLines: string[] = [];
      let closed = false;
      while (i < lines.length) {
        if (OPENUI_CLOSE.test(lines[i])) {
          closed = true;
          i += 1;
          break;
        }
        sourceLines.push(lines[i]);
        i += 1;
      }
      const source = sourceLines.join('\n');
      const kind = isNotifySource(source) ? 'notify' : 'openui';
      const start = starts[openLine];
      const end = closed && i < lines.length ? starts[i] : text.length;
      out.push({ kind, source, closed, start, end });
      continue;
    }

    const fence = line.match(FENCE_OPEN);
    if (fence) {
      const marker = fence[1];
      const char = marker[0];
      markdown.push({ line, index: i });
      i += 1;
      while (i < lines.length) {
        markdown.push({ line: lines[i], index: i });
        const close = lines[i].match(FENCE_CLOSE);
        const done = !!close && close[1][0] === char && close[1].length >= marker.length;
        i += 1;
        if (done) break;
      }
      continue;
    }

    markdown.push({ line, index: i });
    i += 1;
  }

  flushMarkdown();
  if (out.length === 0) out.push({ kind: 'markdown', source: text, closed: true, start: 0, end: text.length });
  return out;
}

export function splitOpenUIBlocks(text: string): Segment[] {
  const out: Segment[] = [];
  for (const seg of scanOpenUIBlocks(text)) {
    if (seg.kind === 'notify') continue;
    if (seg.kind === 'markdown') out.push({ kind: 'markdown', text: seg.source });
    else out.push({ kind: 'openui', source: seg.source, closed: seg.closed });
  }
  return out;
}

export function stripNotifyBlocks(text: string): string {
  const spans = scanOpenUIBlocks(text).filter((seg) => seg.kind === 'notify');
  if (spans.length === 0) return text;
  const intervals: [number, number][] = [];
  for (const seg of spans) {
    let start = seg.start;
    let end = seg.end;
    if (start > 0 && text[start - 1] === '\n') start -= 1;
    else if (end < text.length && text[end] === '\n') end += 1;
    const last = intervals[intervals.length - 1];
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else intervals.push([start, end]);
  }
  let out = '';
  let cursor = 0;
  for (const [start, end] of intervals) {
    if (start > cursor) out += text.slice(cursor, start);
    if (end > cursor) cursor = end;
  }
  out += text.slice(cursor);
  return out.trim().length === 0 ? '' : out;
}
