import { normalizeGrillTitle, parseFullGrillAnswers } from './openui/grill';

export function statusTone(status: string): 'open' | 'waiting-approval' | 'accepted' | 'fixed' {
  if (status === 'waiting-approval' || status === 'accepted' || status === 'fixed') return status;
  return 'open';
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

function grillMarker(title: string, count: number): string {
  return `Grill: ${normalizeGrillTitle(title)} (${count} ${count === 1 ? 'question' : 'questions'})`;
}

export function appendGrillAnswers(text: string, prompt: string): string {
  const parsed = parseFullGrillAnswers(prompt);
  if (parsed && hasGrillAnswers(text, parsed.title, parsed.count)) return text;
  const formatted: string[] = [];
  if (parsed) {
    formatted.push(grillMarker(parsed.title, parsed.count));
    for (const line of parsed.lines) {
      formatted.push(`${line.number}. ${line.question}:`, `  ${line.answer}`);
    }
    if (parsed.also) formatted.push('Broader clarification:', `  ${parsed.also}`);
  }
  const block = (parsed ? formatted : [prompt.trim()]).join('\n');
  const body = text.replace(/\r\n?/g, '\n').trimEnd();
  if (!body) return `## Answers\n\n${block}\n`;
  const lines = body.split('\n');
  const start = lines.findIndex((line) => /^## Answers\s*$/.test(line));
  if (start < 0) return `${body}\n\n## Answers\n\n${block}\n`;
  const next = lines.findIndex((line, index) => index > start && /^## /.test(line));
  const head = lines.slice(0, next < 0 ? lines.length : next).join('\n').trimEnd();
  const tail = next < 0 ? '' : lines.slice(next).join('\n').trimEnd();
  return tail ? `${head}\n\n${block}\n\n${tail}\n` : `${head}\n\n${block}\n`;
}

export function hasGrillAnswers(text: string, title: string, count: number): boolean {
  if (!title.trim() || count < 0) return false;
  const marker = grillMarker(title, count);
  let inAnswers = false;
  for (const line of text.replace(/\r\n?/g, '\n').split('\n')) {
    if (/^## Answers\s*$/.test(line)) {
      inAnswers = true;
      continue;
    }
    if (/^## /.test(line)) {
      inAnswers = false;
      continue;
    }
    if (inAnswers && line.trim() === marker) return true;
  }
  return false;
}

export function wickslateEmbedUrl(projectId: string, page: string, board: string): string {
  return `/ext/wickslate/api/projects/${encodeURIComponent(projectId)}/embed/${encodeURIComponent(page)}/${encodeURIComponent(board)}`;
}

export function fixText(issuePath: string): string {
  return `Fix the issue in ${issuePath}. Read it and view its images with read. When done, set status: fixed in its frontmatter and append a "## Fix notes" section.`;
}

export function splitFront(text: string): { front: string; body: string } {
  const lines = text.split('\n');
  if (lines[0]?.trim() !== '---') return { front: '', body: text };
  const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---');
  if (end < 0) return { front: '', body: text };
  const front = lines.slice(0, end + 1).join('\n') + (end < lines.length - 1 ? '\n' : '');
  return { front, body: lines.slice(end + 1).join('\n') };
}

export function joinFront(front: string, body: string): string {
  return front + body;
}
