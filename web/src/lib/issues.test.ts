import { describe, expect, it } from 'vitest';
import { acceptIssueText, appendGrillAnswers, fixText, hasGrillAnswers, previewText, statusTone, wickslateEmbedUrl } from './issues';

describe('previewText', () => {
  it('rewrites only issue image links to file urls', () => {
    const text = [
      '![shot](attachments/shot.png)',
      '![marked](attachments/sub/marked 1.png)',
      '[log](attachments/log.txt)',
      '![remote](https://example.com/a.png)',
      '[site](https://example.com)'
    ].join('\n');
    expect(previewText(text, '.wick/issues/001-bug')).toBe([
      '![shot](file://.wick/issues/001-bug/attachments/shot.png)',
      '![marked](file://.wick/issues/001-bug/attachments/sub/marked 1.png)',
      '[log](attachments/log.txt)',
      '![remote](https://example.com/a.png)',
      '[site](https://example.com)'
    ].join('\n'));
  });
});

describe('fixText', () => {
  it('names the issue path and the fix steps', () => {
    const out = fixText('.wick/issues/001-bug/issue.md');
    expect(out).toBe('Fix the issue in .wick/issues/001-bug/issue.md. Read it and view its images with read. When done, set status: fixed in its frontmatter and append a "## Fix notes" section.');
  });
});

describe('acceptIssueText', () => {
  it('rewrites waiting-approval to accepted and preserves the body', () => {
    const text = '---\ntitle: Ticket\nstatus: waiting-approval\n---\n\n## Report\n\nbody\n';
    expect(acceptIssueText(text)).toBe('---\ntitle: Ticket\nstatus: accepted\n---\n\n## Report\n\nbody\n');
  });

  it('inserts status when frontmatter has none and leaves text without frontmatter untouched', () => {
    expect(acceptIssueText('---\ntitle: Ticket\n---\nbody')).toBe('---\ntitle: Ticket\nstatus: accepted\n---\nbody');
    expect(acceptIssueText('---\ntitle: Unclosed\nstatus: waiting-approval')).toBe('---\ntitle: Unclosed\nstatus: waiting-approval');
    expect(acceptIssueText('plain body')).toBe('plain body');
  });
});

describe('wickslateEmbedUrl', () => {
  it('encodes the active project, page and board', () => {
    expect(wickslateEmbedUrl('p1', 'session-sidebar', '01-phone-session')).toBe(
      '/ext/wickslate/api/projects/p1/embed/session-sidebar/01-phone-session'
    );
  });
});

describe('appendGrillAnswers', () => {
  it('adds a single Answers section and keeps the existing body', () => {
    const prompt =
      'Grill answers: Board preview placement\n1. Where should it open?: A · Inline board\nBroader clarification: Keep it small';
    expect(appendGrillAnswers('---\ntitle: T\n---\n\nBody\n', prompt)).toBe(
      '---\ntitle: T\n---\n\nBody\n\n## Answers\n\nGrill: Board preview placement (1 question)\n1. Where should it open?:\n  A · Inline board\nBroader clarification:\n  Keep it small\n'
    );
  });

  it('appends under an existing Answers heading and handles an empty body', () => {
    const existing = 'Body\n\n## Answers\n\nFirst round';
    const prompt = 'Grill answers: Round 2\n1. Next?: skipped';
    expect(appendGrillAnswers(existing, prompt)).toBe(
      'Body\n\n## Answers\n\nFirst round\n\nGrill: Round 2 (1 question)\n1. Next?:\n  skipped\n'
    );
    expect(appendGrillAnswers('', prompt)).toBe('## Answers\n\nGrill: Round 2 (1 question)\n1. Next?:\n  skipped\n');
  });

  it('writes the question count in the marker and inserts before the next H2 section', () => {
    const existing = [
      '---',
      'title: T',
      'status: fixed',
      '---',
      '',
      '## Answers',
      '',
      'Grill: Older round (1 question)',
      '1. First?: skipped',
      '',
      '## Fix notes',
      '',
      '### Changed',
      '- kept',
      '',
      '### Verified',
      '- kept too'
    ].join('\n') + '\n';
    const prompt = [
      'Grill answers: Board preview placement',
      '1. Where should it open?: A · Inline board — In the preview',
      '2. How small?: B · Compact row — One line (note: keep it small)',
      'Broader clarification: Keep it small'
    ].join('\n');
    const out = appendGrillAnswers(existing, prompt);
    expect(out).toContain(
      'Grill: Older round (1 question)\n1. First?: skipped\n\nGrill: Board preview placement (2 questions)\n1. Where should it open?:\n  A · Inline board — In the preview\n2. How small?:\n  B · Compact row — One line (note: keep it small)\nBroader clarification:\n  Keep it small\n\n## Fix notes\n\n### Changed\n- kept\n\n### Verified\n- kept too\n'
    );
    expect(out.match(/^Grill: Board preview placement \(2 questions\)$/gm)).toHaveLength(1);
  });

  it('inserts into the first exact Answers section only and preserves later sections', () => {
    const existing = '## Answers\n\nFirst round\n\n## Fix notes\n\n### Changed\n\n## Answers\n\nSecond answers\n';
    const prompt = 'Grill answers: Round 2\n1. Next?: skipped';
    const out = appendGrillAnswers(existing, prompt);
    expect(out).toContain('First round\n\nGrill: Round 2 (1 question)\n1. Next?:\n  skipped\n\n## Fix notes');
    expect(out.indexOf('Round 2')).toBeLessThan(out.indexOf('## Fix notes'));
    expect(out.endsWith('## Answers\n\nSecond answers\n')).toBe(true);
  });

  it('falls back to the raw prompt when the full answer block cannot be parsed', () => {
    expect(appendGrillAnswers('Body', 'not a grill prompt')).toBe('Body\n\n## Answers\n\nnot a grill prompt\n');
  });

  it('does not append the same round twice on retry', () => {
    const prompt = 'Grill answers: Board preview placement\n1. Where should it open?: A · Inline board';
    const first = appendGrillAnswers('Body', prompt);
    expect(appendGrillAnswers(first, prompt)).toBe(first);
  });
});

describe('hasGrillAnswers', () => {
  it('matches normalized title and count markers in every exact Answers section only', () => {
    const saved = [
      '## Answers',
      '',
      'Grill: Round 1 (2 questions)',
      '1. First?: skipped',
      '',
      '## Notes',
      '',
      '## Answers extra',
      '',
      'Grill: Round 9 (9 questions)',
      '',
      '## Answers',
      '',
      'Grill: Issue 008 decisions (1 question)',
      '1. Second?: skipped',
      '',
      '## Fix notes',
      '',
      '### Changed',
      '- kept',
      '',
      '### Answers',
      '',
      'Grill: Round 3 (3 questions)'
    ].join('\n');
    expect(hasGrillAnswers(saved, '  Round\n 1 ', 2)).toBe(true);
    expect(hasGrillAnswers(saved, 'Issue 008 decisions', 1)).toBe(true);
    expect(hasGrillAnswers(saved, 'Round 9', 9)).toBe(false);
    expect(hasGrillAnswers(saved, 'Round 1', 1)).toBe(false);
    expect(hasGrillAnswers(saved, 'Issue 008 decisions', 2)).toBe(false);
    expect(hasGrillAnswers(saved, 'Round 3', 3)).toBe(false);
    expect(hasGrillAnswers(saved, 'Round 1', -1)).toBe(false);
    expect(hasGrillAnswers(saved, '   ', 2)).toBe(false);
  });

  it('rejects legacy count-less markers and only accepts a whole marker line', () => {
    const legacy = '## Answers\n\nGrill: Issue 008 decisions\n1. Old?: skipped\n\n## Fix notes\n';
    expect(hasGrillAnswers(legacy, 'Issue 008 decisions', 1)).toBe(false);
    expect(hasGrillAnswers('## Answers\nGrill: Round 1 (2 questions) extra', 'Round 1', 2)).toBe(false);
    expect(hasGrillAnswers('## Answers\n### Grill: Round 1 (2 questions)', 'Round 1', 2)).toBe(false);
    expect(hasGrillAnswers('## Answers\n  Grill: Round 1 (2 questions)  ', 'Round 1', 2)).toBe(true);
  });
});

describe('statusTone', () => {
  it('maps known statuses and renders unknown ones as open', () => {
    expect(statusTone('open')).toBe('open');
    expect(statusTone('waiting-approval')).toBe('waiting-approval');
    expect(statusTone('accepted')).toBe('accepted');
    expect(statusTone('fixed')).toBe('fixed');
    expect(statusTone('mystery')).toBe('open');
  });
});
