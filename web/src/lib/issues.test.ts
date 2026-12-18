import { describe, expect, it } from 'vitest';
import { acceptIssueText, appendGrillAnswers, fixText, previewText, statusTone, wickslateEmbedUrl } from './issues';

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
      '---\ntitle: T\n---\n\nBody\n\n## Answers\n\nGrill: Board preview placement\n1. Where should it open?:\n  A · Inline board\nBroader clarification:\n  Keep it small\n'
    );
  });

  it('appends under an existing Answers heading and handles an empty body', () => {
    const existing = 'Body\n\n## Answers\n\nFirst round';
    const prompt = 'Grill answers: Round 2\n1. Next?: skipped';
    expect(appendGrillAnswers(existing, prompt)).toBe(
      'Body\n\n## Answers\n\nFirst round\n\nGrill: Round 2\n1. Next?:\n  skipped\n'
    );
    expect(appendGrillAnswers('', prompt)).toBe('## Answers\n\nGrill: Round 2\n1. Next?:\n  skipped\n');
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
