import { splitOpenUIBlocks } from './parser';

type GrillSurface = 'session' | 'issue';
export type GrillQuestion = {
  question: string;
  helper?: string;
  options: { label: string; detail?: string; recommended?: boolean }[];
};
export type GrillAnswer =
  | { kind: 'choice'; choice: number; note: string }
  | { kind: 'custom'; text: string }
  | { kind: 'skipped' };
type GrillParsedAnswers = {
  title: string;
  count: number;
  answers: Map<number, GrillAnswer>;
  also: string;
};
type GrillFullAnswerLine = {
  number: number;
  question: string;
  answer: string;
};
type GrillFullParsedAnswers = GrillParsedAnswers & {
  lines: GrillFullAnswerLine[];
};

export const GRILL_REPLY = Symbol('openui-grill-reply');

function foldLine(value: string): string {
  return value.trim().replace(/\s*\r?\n\s*/g, ' ');
}

function balancedParens(value: string): boolean {
  let depth = 0;
  for (const char of value) {
    if (char === '(') depth += 1;
    else if (char === ')') {
      depth -= 1;
      if (depth < 0) return false;
    }
  }
  return depth === 0;
}

function extractChoiceNote(value: string): { note: string } {
  if (!value.endsWith(')')) return { note: '' };
  let fallback = -1;
  let index = value.indexOf(' (note: ');
  while (index >= 0) {
    const content = value.slice(index + ' (note: '.length, value.length - 1);
    if (fallback < 0) fallback = index;
    if (content.trim() && balancedParens(content)) return { note: foldLine(content) };
    index = value.indexOf(' (note: ', index + 1);
  }
  if (fallback >= 0) {
    const content = value.slice(fallback + ' (note: '.length, value.length - 1);
    if (content.trim()) return { note: foldLine(content) };
  }
  return { note: '' };
}

export function normalizeGrillTitle(title: string): string {
  const normalized = title.trim().replace(/\s+/g, ' ');
  return normalized || 'Grill';
}

export function grillKey(title: string, count: number): string {
  return JSON.stringify([normalizeGrillTitle(title), count]);
}

export function formatGrillAnswerLine(
  question: GrillQuestion,
  answer: GrillAnswer | undefined,
  number: number
): string {
  const base = `${number}. ${question.question}: `;
  if (!answer || answer.kind === 'skipped') return `${base}skipped`;
  if (answer.kind === 'custom') {
    const text = foldLine(answer.text);
    if (!text) return `${base}skipped`;
    return `${base}custom answer — ${text}`;
  }
  const option =
    Number.isInteger(answer.choice) && answer.choice >= 0 ? question.options?.[answer.choice] : undefined;
  if (!option) return `${base}skipped`;
  const letter = String.fromCharCode(65 + answer.choice);
  let line = `${base}${letter} · ${option.label}`;
  const detail = option.detail ? foldLine(option.detail) : '';
  if (detail) line += ` — ${detail}`;
  const note = answer.note ? foldLine(answer.note) : '';
  if (note) line += ` (note: ${note})`;
  return line;
}

function formatCompactAnswerLine(
  question: GrillQuestion,
  answer: GrillAnswer | undefined,
  number: number
): string {
  if (!answer || answer.kind === 'skipped') return `${number} skipped`;
  if (answer.kind === 'custom') {
    const text = foldLine(answer.text);
    return text ? `${number}: ${text}` : `${number} skipped`;
  }
  const option =
    Number.isInteger(answer.choice) && answer.choice >= 0 ? question.options?.[answer.choice] : undefined;
  if (!option) return `${number} skipped`;
  const letter = String.fromCharCode(97 + answer.choice);
  const note = answer.note ? foldLine(answer.note) : '';
  return note ? `${number}${letter} — ${note}` : `${number}${letter}`;
}

export function formatGrillAnswers(
  title: string,
  questions: GrillQuestion[],
  answers: Record<number, GrillAnswer | undefined>,
  finalText: string,
  surface: GrillSurface = 'issue'
): string {
  const compact = surface === 'session';
  const lines = [`Grill answers: ${normalizeGrillTitle(title)}`];
  for (let index = 0; index < questions.length; index += 1) {
    const question = questions[index];
    if (!question) continue;
    lines.push(
      compact
        ? formatCompactAnswerLine(question, answers[index], index + 1)
        : formatGrillAnswerLine(question, answers[index], index + 1)
    );
  }
  const also = foldLine(finalText);
  if (also) lines.push(compact ? `Also: ${also}` : `Broader clarification: ${also}`);
  return lines.join('\n');
}

function parseFullLine(line: string): { line: GrillFullAnswerLine; answer: GrillAnswer } | null {
  const numbered = line.match(/^([1-9]\d*)\.\s+(.+)$/);
  if (!numbered) return null;
  const number = Number(numbered[1]);
  const rest = numbered[2];
  const candidates: { kind: 'choice' | 'custom' | 'skipped'; question: string; match: RegExpMatchArray; index: number }[] = [];
  const choice = rest.match(/^(.+?): ([A-Z]) · (.+)$/);
  if (choice && choice[1].trim()) candidates.push({ kind: 'choice', question: choice[1], match: choice, index: choice[1].length });
  const custom = rest.match(/^(.+?): custom answer — (.+)$/);
  if (custom && custom[1].trim()) candidates.push({ kind: 'custom', question: custom[1], match: custom, index: custom[1].length });
  const skipped = rest.match(/^(.+?): skipped$/);
  if (skipped && skipped[1].trim()) candidates.push({ kind: 'skipped', question: skipped[1], match: skipped, index: skipped[1].length });
  if (candidates.length === 0) return null;
  candidates.sort((a, b) => a.index - b.index);
  const picked = candidates[0]!;
  if (picked.kind === 'choice') {
    const letter = picked.match[2]!;
    const value = picked.match[3]!;
    const { note } = extractChoiceNote(value);
    return {
      line: { number, question: picked.question, answer: `${letter} · ${value}` },
      answer: { kind: 'choice', choice: letter.charCodeAt(0) - 65, note }
    };
  }
  if (picked.kind === 'custom') {
    const rawText = picked.match[2]!;
    const text = foldLine(rawText);
    if (!text) return null;
    return {
      line: { number, question: picked.question, answer: `custom answer — ${rawText}` },
      answer: { kind: 'custom', text }
    };
  }
  return {
    line: { number, question: picked.question, answer: 'skipped' },
    answer: { kind: 'skipped' }
  };
}

export function parseFullGrillAnswers(prompt: string): GrillFullParsedAnswers | null {
  const raw = prompt.trim().replace(/\r\n?/g, '\n');
  if (!raw) return null;
  const lines = raw.split('\n');
  const header = lines[0]?.match(/^Grill answers:\s*(.*)$/);
  if (!header || !header[1]?.trim()) return null;
  const title = normalizeGrillTitle(header[1]);
  const parsedLines: GrillFullAnswerLine[] = [];
  const answers = new Map<number, GrillAnswer>();
  let also = '';
  for (let index = 1; index < lines.length; index += 1) {
    const line = lines[index]!;
    if (!line.trim()) return null;
    const broader = line.match(/^Broader clarification:\s*(.*)$/);
    if (broader) {
      if (index !== lines.length - 1) return null;
      const value = foldLine(broader[1] ?? '');
      if (!value) return null;
      also = value;
      continue;
    }
    const parsed = parseFullLine(line);
    if (!parsed || answers.has(parsed.line.number)) return null;
    parsedLines.push(parsed.line);
    answers.set(parsed.line.number, parsed.answer);
  }
  return { title, count: parsedLines.length, answers, also, lines: parsedLines };
}

export function parseGrillAnswers(text: string): GrillParsedAnswers | null {
  const raw = text.trim().replace(/\r\n?/g, '\n');
  if (!raw) return null;
  const lines = raw.split('\n');
  const header = lines[0]?.match(/^Grill answers:\s*(.*)$/);
  if (!header || !header[1]?.trim()) return null;
  const title = normalizeGrillTitle(header[1]);
  const answers = new Map<number, GrillAnswer>();
  let also = '';
  for (let index = 1; index < lines.length; index += 1) {
    const line = lines[index]!;
    if (!line.trim()) return null;
    const alsoMatch = line.match(/^Also: (.+)$/);
    if (alsoMatch) {
      if (index !== lines.length - 1) return null;
      const value = foldLine(alsoMatch[1] ?? '');
      if (!value) return null;
      also = value;
      continue;
    }
    const choice = line.match(/^([1-9]\d*)([a-z])(?: — (.+))?$/);
    if (choice) {
      const number = Number(choice[1]);
      const note = foldLine(choice[3] ?? '');
      if (choice[3] !== undefined && !note) return null;
      if (answers.has(number)) return null;
      answers.set(number, { kind: 'choice', choice: choice[2]!.charCodeAt(0) - 97, note });
      continue;
    }
    const custom = line.match(/^([1-9]\d*): (.+)$/);
    if (custom) {
      const number = Number(custom[1]);
      const value = foldLine(custom[2] ?? '');
      if (!value || answers.has(number)) return null;
      answers.set(number, { kind: 'custom', text: value });
      continue;
    }
    const skipped = line.match(/^([1-9]\d*) skipped$/);
    if (skipped) {
      const number = Number(skipped[1]);
      if (answers.has(number)) return null;
      answers.set(number, { kind: 'skipped' });
      continue;
    }
    return null;
  }
  if (answers.size === 0) return null;
  return { title, count: answers.size, answers, also };
}

type GrillPairItem = { id: string; kind: string; text?: string };
type AssistantEntry = { id: string; text: string; keys: (string | null)[] | null };
type ReplyCacheEntry = { text: string; parsed: GrillParsedAnswers | null };
export type GrillPairing = {
  replyForBlock: Map<string, string>;
  pairedReplies: Set<string>;
  keysByAssistant: Map<string, (string | null)[]>;
};

export function createGrillPairing(
  readKey: (source: string, closed: boolean) => string | null,
  parseReply: (text: string) => GrillParsedAnswers | null = parseGrillAnswers
) {
  const assistantCache = new Map<string, { text: string; keys: (string | null)[] }>();
  const replyCache = new Map<string, ReplyCacheEntry>();
  let lastSignature: string | null = null;
  let lastPairing: GrillPairing | null = null;

  function keysFor(entry: AssistantEntry): (string | null)[] {
    if (entry.keys) return entry.keys;
    const cached = assistantCache.get(entry.id);
    if (cached && cached.text === entry.text) {
      entry.keys = cached.keys;
      return cached.keys;
    }
    const keys = splitOpenUIBlocks(entry.text).map((part) =>
      part.kind === 'openui' ? readKey(part.source, part.closed) : null
    );
    assistantCache.set(entry.id, { text: entry.text, keys });
    entry.keys = keys;
    return keys;
  }

  function parseFor(item: GrillPairItem): GrillParsedAnswers | null {
    const text = item.text ?? '';
    const cached = replyCache.get(item.id);
    if (cached && cached.text === text) return cached.parsed;
    const parsed = parseReply(text);
    replyCache.set(item.id, { text, parsed });
    return parsed;
  }

  function pair(items: GrillPairItem[], signature: string): GrillPairing {
    if (lastPairing && signature === lastSignature) return lastPairing;
    const replyForBlock = new Map<string, string>();
    const pairedReplies = new Set<string>();
    const keysByAssistant = new Map<string, (string | null)[]>();
    const assistants: AssistantEntry[] = [];
    for (const item of items) {
      if (item.kind === 'assistant') {
        assistants.push({ id: item.id, text: item.text ?? '', keys: null });
        continue;
      }
      if (item.kind !== 'user' && item.kind !== 'steer') continue;
      const parsed = parseFor(item);
      if (!parsed) continue;
      const key = grillKey(parsed.title, parsed.count);
      for (let index = assistants.length - 1; index >= 0; index -= 1) {
        const entry = assistants[index]!;
        const keys = keysFor(entry);
        if (!keys.includes(key)) continue;
        keysByAssistant.set(entry.id, keys);
        replyForBlock.set(entry.id + key, item.text ?? '');
        pairedReplies.add(item.id);
        break;
      }
    }
    const pairing = { replyForBlock, pairedReplies, keysByAssistant };
    lastSignature = signature;
    lastPairing = pairing;
    return pairing;
  }

  return { pair };
}
