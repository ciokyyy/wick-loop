export type Point = { x: number; y: number };
export type Mark =
  | { kind: 'circle'; x: number; y: number; rx: number; ry: number }
  | { kind: 'arrow'; from: Point; to: Point }
  | { kind: 'free'; points: Point[] };

export const MAX_BAKED_BYTES = 9 * 1024 * 1024;

export function circleFromDrag(a: Point, b: Point): Mark {
  return {
    kind: 'circle',
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    rx: Math.abs(b.x - a.x),
    ry: Math.abs(b.y - a.y)
  };
}

export function arrowHead(from: Point, to: Point): { left: Point; right: Point } {
  const angle = Math.atan2(to.y - from.y, to.x - from.x);
  const length = Math.min(14, Math.hypot(to.x - from.x, to.y - from.y) * 0.4);
  const spread = Math.PI / 6;
  return {
    left: {
      x: to.x - length * Math.cos(angle - spread),
      y: to.y - length * Math.sin(angle - spread)
    },
    right: {
      x: to.x - length * Math.cos(angle + spread),
      y: to.y - length * Math.sin(angle + spread)
    }
  };
}

export function drawMarks(ctx: CanvasRenderingContext2D, marks: Mark[]) {
  for (const mark of marks) {
    ctx.beginPath();
    if (mark.kind === 'circle') {
      ctx.ellipse(mark.x + mark.rx, mark.y + mark.ry, mark.rx, mark.ry, 0, 0, Math.PI * 2);
    } else if (mark.kind === 'arrow') {
      const head = arrowHead(mark.from, mark.to);
      ctx.moveTo(mark.from.x, mark.from.y);
      ctx.lineTo(mark.to.x, mark.to.y);
      ctx.moveTo(mark.to.x, mark.to.y);
      ctx.lineTo(head.left.x, head.left.y);
      ctx.moveTo(mark.to.x, mark.to.y);
      ctx.lineTo(head.right.x, head.right.y);
    } else {
      const [first, ...rest] = mark.points;
      if (!first) continue;
      ctx.moveTo(first.x, first.y);
      for (const point of rest) ctx.lineTo(point.x, point.y);
    }
    ctx.stroke();
  }
}

export function previewText(text: string, issuePath: string): string {
  const base = issuePath.replace(/\/$/, '');
  return text.replace(/!\[([^\]]*)\]\(attachments\/([^)]+)\)/g, `![$1](file://${base}/attachments/$2)`);
}

export function acceptIssueText(text: string): string {
  const lines = text.split('\n');
  if (lines[0]?.trim() !== '---') return text;
  const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---');
  if (end < 0) return text;
  const statusIndex = lines.findIndex((line, index) => index > 0 && index < end && /^\s*status\s*:/.test(line));
  if (statusIndex >= 0) lines[statusIndex] = 'status: accepted';
  else lines.splice(end, 0, 'status: accepted');
  return lines.join('\n');
}

export function appendGrillAnswers(text: string, prompt: string): string {
  const lines = prompt.trim().split('\n');
  const heading = lines.shift() ?? '';
  const title = heading.match(/^Grill answers:\s*(.*)$/)?.[1]?.trim() ?? '';
  const formatted: string[] = [];
  if (title) formatted.push(`Grill: ${title}`);
  for (const line of lines) {
    const answer = line.match(/^(\d+\.\s+.*?):\s(.*)$/);
    if (answer) {
      formatted.push(`${answer[1]}:`, `  ${answer[2]}`);
      continue;
    }
    if (line.startsWith('Broader clarification:')) {
      formatted.push('Broader clarification:', `  ${line.slice('Broader clarification:'.length).trim()}`);
      continue;
    }
    if (line.trim()) formatted.push(line);
  }
  const block = (formatted.length > 0 ? formatted : [prompt.trim()]).join('\n');
  const body = text.trimEnd();
  if (!body) return `## Answers\n\n${block}\n`;
  if (/^## Answers\s*$/m.test(body)) return `${body}\n\n${block}\n`;
  return `${body}\n\n## Answers\n\n${block}\n`;
}

export function wickslateEmbedUrl(projectId: string, page: string, board: string): string {
  return `/ext/wickslate/api/projects/${encodeURIComponent(projectId)}/embed/${encodeURIComponent(page)}/${encodeURIComponent(board)}`;
}

export function fixText(issuePath: string): string {
  return `Fix the issue in ${issuePath}. Read it and view its images with read. When done, set status: fixed in its frontmatter and append a "## Fix notes" section.`;
}

export async function bakeSize(encode: (scale: number) => Promise<Blob>): Promise<{ blob: Blob; scale: number }> {
  let scale = 1;
  let blob = await encode(scale);
  for (let i = 0; i < 4 && blob.size > MAX_BAKED_BYTES; i++) {
    scale *= 0.75;
    blob = await encode(scale);
  }
  if (blob.size > MAX_BAKED_BYTES) throw new Error('Marked image is still too large after downscaling.');
  return { blob, scale };
}
