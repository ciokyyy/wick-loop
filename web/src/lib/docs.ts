import type { DocSummaryDto } from '$lib/api/types';
import { normalizeGrillTitle, parseFullGrillAnswers } from './openui/grill';

type DocStatus = 'open' | 'in-progress' | 'blocked' | 'done';
type DocResolution = 'fixed' | 'accepted' | 'parked';

interface NormalizedDocStatus {
  status: DocStatus;
  resolution: DocResolution | null;
}

interface DocSpecGroup {
  spec: string;
  docs: DocSummaryDto[];
}

interface GroupedDocs {
  specs: DocSpecGroup[];
  issues: DocSummaryDto[];
  adrs: DocSummaryDto[];
  guides: DocSummaryDto[];
  repo: DocSummaryDto[];
}

const RESOLUTIONS: DocResolution[] = ['fixed', 'accepted', 'parked'];

function validResolution(value: string | null | undefined): DocResolution | null {
  const normalized = (value ?? '').trim().toLowerCase();
  return RESOLUTIONS.includes(normalized as DocResolution) ? (normalized as DocResolution) : null;
}

export function normalizeStatus(status?: string | null, resolution?: string | null): NormalizedDocStatus {
  const raw = (status ?? '').trim().toLowerCase();
  let derived: DocStatus = 'open';
  let implied: DocResolution | null = null;
  if (raw === 'open' || raw === 'todo') derived = 'open';
  else if (raw === 'in-progress' || raw === 'in-review' || raw === 'waiting-approval') derived = 'in-progress';
  else if (raw === 'blocked') derived = 'blocked';
  else if (raw === 'parked') {
    derived = 'blocked';
    implied = 'parked';
  } else if (raw === 'done') derived = 'done';
  else if (raw === 'fixed') {
    derived = 'done';
    implied = 'fixed';
  } else if (raw === 'accepted') {
    derived = 'done';
    implied = 'accepted';
  }
  return { status: derived, resolution: validResolution(resolution) ?? implied };
}

export function statusTone(status: string): DocStatus {
  return normalizeStatus(status).status;
}

export function previewText(text: string, docDir: string): string {
  const base = docDir.replace(/\/$/, '');
  return text.replace(/!\[([^\]]*)\]\(attachments\/([^)]+)\)/g, `![$1](file://${base}/attachments/$2)`);
}

export function acceptDocText(text: string): string {
  const lines = text.split('\n');
  if (lines[0]?.trim() !== '---') return text;
  const end = lines.findIndex((line, index) => index > 0 && line.trim() === '---');
  if (end < 0) return text;
  const statusIndex = lines.findIndex((line, index) => index > 0 && index < end && /^\s*status\s*:/.test(line));
  const resolutionIndex = lines.findIndex((line, index) => index > 0 && index < end && /^\s*resolution\s*:/.test(line));
  if (statusIndex >= 0 && resolutionIndex >= 0) {
    lines[statusIndex] = 'status: done';
    lines[resolutionIndex] = 'resolution: accepted';
  } else if (statusIndex >= 0) {
    lines[statusIndex] = 'status: done';
    lines.splice(statusIndex + 1, 0, 'resolution: accepted');
  } else if (resolutionIndex >= 0) {
    lines[resolutionIndex] = 'resolution: accepted';
    lines.splice(resolutionIndex, 0, 'status: done');
  } else {
    lines.splice(end, 0, 'status: done', 'resolution: accepted');
  }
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

export function fixText(docPath: string): string {
  return `Fix the issue in ${docPath}. Read it and view its images with read. When done, set status: done and resolution: fixed in its frontmatter and append a "## Fix notes" section.`;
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

function specOf(doc: DocSummaryDto): string | null {
  if (doc.spec) return doc.spec;
  const match = doc.path.match(/^\.wick\/docs\/specs\/([^/]+)\//);
  return match ? match[1] : null;
}

function specDocRank(doc: DocSummaryDto): number {
  if (doc.path.endsWith('/decisions.md')) return 0;
  if (doc.path.endsWith('/design.md')) return 1;
  if (doc.path.endsWith('/build-log.md')) return 2;
  if (doc.path.includes('/issues/')) return 3;
  return 4;
}

export function groupDocs(docs: DocSummaryDto[]): GroupedDocs {
  const specs = new Map<string, DocSummaryDto[]>();
  const issues: DocSummaryDto[] = [];
  const adrs: DocSummaryDto[] = [];
  const guides: DocSummaryDto[] = [];
  const repo: DocSummaryDto[] = [];
  for (const doc of docs) {
    const spec = specOf(doc);
    if (spec) {
      const list = specs.get(spec) ?? [];
      list.push(doc);
      specs.set(spec, list);
      continue;
    }
    if (doc.kind === 'issue' || doc.path.startsWith('.wick/docs/issues/')) issues.push(doc);
    else if (doc.kind === 'adr' || doc.path.startsWith('.wick/docs/adr/')) adrs.push(doc);
    else if (doc.kind === 'guide' || doc.path.startsWith('.wick/docs/guides/')) guides.push(doc);
    else repo.push(doc);
  }
  const byPath = (a: DocSummaryDto, b: DocSummaryDto) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  issues.sort(byPath);
  adrs.sort(byPath);
  guides.sort(byPath);
  repo.sort(byPath);
  return {
    specs: [...specs.entries()]
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([spec, list]) => ({
        spec,
        docs: list.sort((a, b) => specDocRank(a) - specDocRank(b) || byPath(a, b))
      })),
    issues,
    adrs,
    guides,
    repo
  };
}
