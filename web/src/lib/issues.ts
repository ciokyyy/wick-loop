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
