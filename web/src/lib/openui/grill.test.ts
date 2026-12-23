import { describe, expect, it } from 'vitest';
import {
  createGrillPairing,
  formatGrillAnswerLine,
  formatGrillAnswers,
  grillKey,
  normalizeGrillTitle,
  parseFullGrillAnswers,
  parseGrillAnswers,
  type GrillAnswer,
  type GrillQuestion
} from './grill';

const questions: GrillQuestion[] = [
  {
    question: 'Where: should it open?',
    options: [
      { label: 'Inline board', detail: 'In (note: preview): top — quick' },
      { label: 'Composer' }
    ]
  },
  {
    question: 'After sending?',
    options: [{ label: 'Collapse' }, { label: 'Keep open', detail: 'Leave it visible' }]
  },
  {
    question: 'Anything custom?',
    options: [{ label: 'No' }]
  },
  {
    question: 'Skip this?',
    options: [{ label: 'Yes' }]
  }
];

const answers: Record<number, GrillAnswer> = {
  0: { kind: 'choice', choice: 0, note: 'keep : this — (note: inner)' },
  1: { kind: 'choice', choice: 0, note: '' },
  2: { kind: 'custom', text: 'use — this: text' },
  3: { kind: 'skipped' }
};

describe('normalizeGrillTitle and grillKey', () => {
  it('trims and folds title whitespace and keys by normalized title and count', () => {
    expect(normalizeGrillTitle('  Board:\n preview   placement ')).toBe('Board: preview placement');
    expect(normalizeGrillTitle('   ')).toBe('Grill');
    expect(grillKey(' Board ', 2)).toBe(grillKey('Board', 2));
    expect(grillKey('Board', 2)).not.toBe(grillKey('Board', 3));
  });
});

describe('full Grill answer formatting', () => {
  it('formats choices with details and notes, custom text, skipped answers and clarification', () => {
    const prompt = formatGrillAnswers(
      ' Board:\n preview  placement ',
      questions,
      answers,
      '  keep it small:\n yes  ',
      'issue'
    );
    expect(prompt).toBe(
      [
        'Grill answers: Board: preview placement',
        '1. Where: should it open?: A · Inline board — In (note: preview): top — quick (note: keep : this — (note: inner))',
        '2. After sending?: A · Collapse',
        '3. Anything custom?: custom answer — use — this: text',
        '4. Skip this?: skipped',
        'Broader clarification: keep it small: yes'
      ].join('\n')
    );
  });

  it('omits detail and note suffixes when empty and renders invalid choices as skipped', () => {
    const line = formatGrillAnswerLine(
      questions[1],
      { kind: 'choice', choice: 0, note: '   ' },
      2
    );
    expect(line).toBe('2. After sending?: A · Collapse');
    expect(formatGrillAnswerLine(questions[1], { kind: 'choice', choice: 9, note: 'x' }, 2)).toBe(
      '2. After sending?: skipped'
    );
    expect(formatGrillAnswers('Round', questions.slice(0, 1), { 0: { kind: 'choice', choice: 1, note: '' } }, '', 'issue')).toBe(
      'Grill answers: Round\n1. Where: should it open?: B · Composer'
    );
  });

  it('includes detail when non-empty and formats custom and skipped display lines', () => {
    expect(formatGrillAnswerLine(questions[1], { kind: 'choice', choice: 1, note: '' }, 2)).toBe(
      '2. After sending?: B · Keep open — Leave it visible'
    );
    expect(formatGrillAnswerLine(questions[2], { kind: 'custom', text: 'a — b: c' }, 3)).toBe(
      '3. Anything custom?: custom answer — a — b: c'
    );
    expect(formatGrillAnswerLine(questions[3], { kind: 'skipped' }, 4)).toBe('4. Skip this?: skipped');
  });
});

describe('parseFullGrillAnswers', () => {
  it('round-trips the full format with colons, em dashes and note-like text', () => {
    const prompt = formatGrillAnswers(' Board:\n preview  placement ', questions, answers, 'keep it small:\n yes', 'issue');
    const parsed = parseFullGrillAnswers(prompt);
    expect(parsed).not.toBeNull();
    expect(parsed?.title).toBe('Board: preview placement');
    expect(parsed?.count).toBe(4);
    expect(parsed?.also).toBe('keep it small: yes');
    expect(parsed?.answers.get(1)).toEqual({ kind: 'choice', choice: 0, note: 'keep : this — (note: inner)' });
    expect(parsed?.answers.get(2)).toEqual({ kind: 'choice', choice: 0, note: '' });
    expect(parsed?.answers.get(3)).toEqual({ kind: 'custom', text: 'use — this: text' });
    expect(parsed?.answers.get(4)).toEqual({ kind: 'skipped' });
    expect(parsed?.lines.map((line) => (`${line.number}. ${line.question}: ${line.answer}`))).toEqual(prompt.split('\n').slice(1, 5));
    const mapped = Object.fromEntries([...parsed!.answers].map(([number, answer]) => [number - 1, answer]));
    expect(formatGrillAnswers(parsed!.title, questions, mapped, parsed!.also, 'issue')).toBe(prompt);
  });

  it('round-trips detail-less choices, custom colons and skipped answers without clarification', () => {
    const prompt = [
      'Grill answers: Round',
      '1. Why: now?: B · Keep open',
      '2. Free text?: custom answer — with — dash: and colon',
      '3. Done?: skipped'
    ].join('\n');
    const parsed = parseFullGrillAnswers(prompt);
    expect(parsed?.title).toBe('Round');
    expect(parsed?.count).toBe(3);
    expect(parsed?.also).toBe('');
    expect(parsed?.answers.get(1)).toEqual({ kind: 'choice', choice: 1, note: '' });
    expect(parsed?.answers.get(2)).toEqual({ kind: 'custom', text: 'with — dash: and colon' });
    expect(parsed?.answers.get(3)).toEqual({ kind: 'skipped' });
    expect(parsed?.lines[0]).toEqual({ number: 1, question: 'Why: now?', answer: 'B · Keep open' });
  });

  it('returns null for malformed prompts', () => {
    const malformed = [
      '',
      '1. Question?: skipped',
      'Grill answers:   \n1. Question?: skipped',
      'Grill answers: Round\n\n1. Question?: skipped',
      'Grill answers: Round\n1. Question: maybe',
      'Grill answers: Round\n1. Question?: skipped\n1. Again?: skipped',
      'Grill answers: Round\n0. Question?: skipped',
      'Grill answers: Round\nBroader clarification: first\n1. Question?: skipped',
      'Grill answers: Round\n1. Question?: skipped\nBroader clarification:   ',
      'Grill answers: Round\nnot a numbered line',
      'Grill answers: Round\n1. Question?: skipped extra'
    ];
    for (const prompt of malformed) {
      expect(parseFullGrillAnswers(prompt), prompt).toBeNull();
    }
  });
});

describe('compact Session Grill formatting', () => {
  it('formats compact choices with notes, custom text, skipped answers and clarification', () => {
    const prompt = formatGrillAnswers(
      ' Board:\n preview  placement ',
      questions,
      answers,
      '  keep it small:\n yes  ',
      'session'
    );
    expect(prompt).toBe(
      [
        'Grill answers: Board: preview placement',
        '1a — keep : this — (note: inner)',
        '2a',
        '3: use — this: text',
        '4 skipped',
        'Also: keep it small: yes'
      ].join('\n')
    );
  });

  it('omits whitespace-only notes and clarification and renders invalid choices or empty custom text as skipped', () => {
    expect(
      formatGrillAnswers(
        'Round',
        questions.slice(0, 3),
        {
          0: { kind: 'choice', choice: 1, note: '   ' },
          1: { kind: 'choice', choice: 9, note: 'ignored' },
          2: { kind: 'custom', text: '  \n  ' }
        },
        '   ',
        'session'
      )
    ).toBe('Grill answers: Round\n1b\n2 skipped\n3 skipped');
  });
});

describe('parseGrillAnswers', () => {
  it('round-trips compact answers with colons, em dashes and note-like text', () => {
    const prompt = formatGrillAnswers(
      ' Board:\n preview  placement ',
      questions,
      answers,
      'keep it small:\n yes',
      'session'
    );
    const parsed = parseGrillAnswers(prompt);
    expect(parsed).not.toBeNull();
    expect(parsed?.title).toBe('Board: preview placement');
    expect(parsed?.count).toBe(4);
    expect(parsed?.also).toBe('keep it small: yes');
    expect(parsed?.answers.size).toBe(4);
    expect(parsed?.answers.get(1)).toEqual({ kind: 'choice', choice: 0, note: 'keep : this — (note: inner)' });
    expect(parsed?.answers.get(2)).toEqual({ kind: 'choice', choice: 0, note: '' });
    expect(parsed?.answers.get(3)).toEqual({ kind: 'custom', text: 'use — this: text' });
    expect(parsed?.answers.get(4)).toEqual({ kind: 'skipped' });
  });

  it('parses compact custom text and notes containing colons and em dashes', () => {
    const parsed = parseGrillAnswers(
      'Grill answers: Round\n1: with — dash: and colon\n2b — note: value — more\n3 skipped'
    );
    expect(parsed?.title).toBe('Round');
    expect(parsed?.count).toBe(3);
    expect(parsed?.also).toBe('');
    expect(parsed?.answers.get(1)).toEqual({ kind: 'custom', text: 'with — dash: and colon' });
    expect(parsed?.answers.get(2)).toEqual({ kind: 'choice', choice: 1, note: 'note: value — more' });
    expect(parsed?.answers.get(3)).toEqual({ kind: 'skipped' });
  });

  it('renders parsed compact answers through the displayed answer line helper', () => {
    const parsed = parseGrillAnswers('Grill answers: Round\n1b — add context\n2 skipped');
    expect(formatGrillAnswerLine(questions[0], parsed?.answers.get(1), 1)).toBe(
      '1. Where: should it open?: B · Composer (note: add context)'
    );
    expect(formatGrillAnswerLine(questions[1], parsed?.answers.get(2), 2)).toBe(
      '2. After sending?: skipped'
    );
  });

  it('returns null for malformed compact replies', () => {
    const malformed = [
      '',
      'Grill answers: Round',
      'Grill answers:   \n1a',
      'Grill answers: Round\n\n1a',
      'Grill answers: Round\n1a\n\nAlso: extra',
      'Grill answers: Round\n1A',
      'Grill answers: Round\n0a',
      'Grill answers: Round\n01a',
      'Grill answers: Round\n1a\n1b',
      'Grill answers: Round\n1a — ',
      'Grill answers: Round\n1a —    ',
      'Grill answers: Round\n1: ',
      'Grill answers: Round\n1:    ',
      'Grill answers: Round\n1  skipped',
      'Grill answers: Round\n1 skipped extra',
      'Grill answers: Round\nAlso: first\n1a',
      'Grill answers: Round\n1a\nAlso: one\nAlso: two',
      'Grill answers: Round\n1a\nAlso:   ',
      'Grill answers: Round\nnot numbered',
      'Grill answers: Round\n1. Full form?: A · Inline feed'
    ];
    for (const reply of malformed) expect(parseGrillAnswers(reply), reply).toBeNull();
  });
});

describe('grill feed pairing', () => {
  const block = (key: string) => '```openui\n' + key + '\n```';
  const assistant = (id: string, text: string) => ({ id, kind: 'assistant', text });
  const reply = (id: string, text: string) => ({ id, kind: 'user', text });
  const readKey = (source: string, closed: boolean) => (closed ? source : null);

  it('pairs a reply to an earlier matching Grill block when later assistant and tool items follow', () => {
    const first = grillKey('Round 1', 2);
    const second = grillKey('Round 2', 1);
    const text = 'Grill answers: Round 1\n1a\n2 skipped';
    const items = [
      assistant('a1', block(first)),
      assistant('a2', block(second)),
      { id: 't1', kind: 'tool' },
      reply('u1', text),
      assistant('a3', block(grillKey('Round 3', 1))),
      { id: 't2', kind: 'tool' }
    ];
    const pairing = createGrillPairing(readKey);
    const result = pairing.pair(items, 'sig-1');
    expect(result.pairedReplies.has('u1')).toBe(true);
    expect(result.replyForBlock.get('a1' + first)).toBe(text);
    expect(result.replyForBlock.has('a2' + second)).toBe(false);
    expect(result.keysByAssistant.get('a1')).toEqual([first]);
  });

  it('pairs different Grill keys inside one assistant item and aligns keys to parts', () => {
    const first = grillKey('First round', 1);
    const second = grillKey('Second round', 2);
    const items = [
      assistant('a1', `Intro\n\n${block(first)}\n\nMiddle\n\n${block(second)}`),
      reply('u1', 'Grill answers: First round\n1a'),
      reply('u2', 'Grill answers: Second round\n1 skipped\n2: custom')
    ];
    const result = createGrillPairing(readKey).pair(items, 'sig-2');
    expect(result.pairedReplies.has('u1')).toBe(true);
    expect(result.pairedReplies.has('u2')).toBe(true);
    expect(result.replyForBlock.get('a1' + first)).toBe('Grill answers: First round\n1a');
    expect(result.replyForBlock.get('a1' + second)).toBe('Grill answers: Second round\n1 skipped\n2: custom');
    expect(result.keysByAssistant.get('a1')).toEqual([null, first, null, second]);
  });

  it('leaves mismatched, legacy, unparseable and unpaired replies raw', () => {
    const key = grillKey('Round 1', 2);
    const items = [
      assistant('a1', block(key)),
      reply('u-title', 'Grill answers: Other round\n1a\n2 skipped'),
      reply('u-count', 'Grill answers: Round 1\n1a'),
      reply('u-legacy', 'Grill answers: Round 1\n1. Where?: A · Inline feed\n2. After?: skipped'),
      reply('u-plain', 'Plain words'),
      assistant('a2', 'No Grill here'),
      reply('u-none', 'Grill answers: Later\n1a')
    ];
    const result = createGrillPairing(readKey).pair(items, 'sig-3');
    expect(result.pairedReplies.size).toBe(0);
    expect(result.replyForBlock.size).toBe(0);
  });

  it('does not key streaming or invalid blocks', () => {
    const key = grillKey('Round 1', 1);
    const items = [
      assistant('a1', '```openui\n' + key),
      reply('u1', 'Grill answers: Round 1\n1a')
    ];
    const result = createGrillPairing((source, closed) => (closed ? source : null)).pair(items, 'sig-4');
    expect(result.pairedReplies.size).toBe(0);
  });

  it('resolves duplicate replies to the latest reply for that pair', () => {
    const key = grillKey('Round 1', 1);
    const items = [
      assistant('a1', block(key)),
      reply('u1', 'Grill answers: Round 1\n1a'),
      reply('u2', 'Grill answers: Round 1\n1b')
    ];
    const result = createGrillPairing(readKey).pair(items, 'sig-5');
    expect(result.pairedReplies.has('u1')).toBe(true);
    expect(result.pairedReplies.has('u2')).toBe(true);
    expect(result.replyForBlock.get('a1' + key)).toBe('Grill answers: Round 1\n1b');
  });

  it('memoizes parsed replies and assistant keys across unchanged streaming chunks', () => {
    const key = grillKey('Round 1', 1);
    let keyReads = 0;
    let parses = 0;
    const pairing = createGrillPairing(
      (source, closed) => {
        keyReads += 1;
        return closed ? source : null;
      },
      (text) => {
        parses += 1;
        return parseGrillAnswers(text);
      }
    );
    const a = assistant('a1', block(key));
    const u1 = reply('u1', 'Grill answers: Round 1\n1a');
    const sig1 = JSON.stringify([[u1.id, u1.text]]);
    const first = pairing.pair([a, u1], sig1);
    expect(keyReads).toBe(1);
    expect(parses).toBe(1);

    const streamed = { ...a, text: a.text + '\nMore prose' };
    const cached = pairing.pair([streamed, u1], sig1);
    expect(cached).toBe(first);
    expect(keyReads).toBe(1);
    expect(parses).toBe(1);

    const u2 = reply('u2', 'Grill answers: Round 1\n1b');
    const sig2 = JSON.stringify([
      [u1.id, u1.text],
      [u2.id, u2.text]
    ]);
    const second = pairing.pair([streamed, u1, u2], sig2);
    expect(second).not.toBe(first);
    expect(second.pairedReplies.has('u2')).toBe(true);
    expect(keyReads).toBe(2);
    expect(parses).toBe(2);

    const u3 = reply('u3', 'Grill answers: Round 1\n1c');
    const sig3 = JSON.stringify([
      [u1.id, u1.text],
      [u2.id, u2.text],
      [u3.id, u3.text]
    ]);
    pairing.pair([streamed, u1, u2, u3], sig3);
    expect(keyReads).toBe(2);
    expect(parses).toBe(3);
  });
});
