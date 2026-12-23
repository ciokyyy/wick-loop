import { describe, expect, it } from 'vitest';
import type { DocSummaryDto } from '$lib/api/types';
import {
  acceptDocText,
  appendGrillAnswers,
  docTemplate,
  fixText,
  groupDocs,
  hasGrillAnswers,
  joinFront,
  normalizeStatus,
  previewText,
  proposeIgnoreFix,
  splitFront,
  statusTone,
  templateDiagnostics,
  wickslateEmbedUrl
} from './docs';

const doc = (patch: Partial<DocSummaryDto> & Pick<DocSummaryDto, 'path' | 'title' | 'kind'>): DocSummaryDto => ({
  status: 'open',
  local: false,
  trackingManaged: true,
  ignored: false,
  ...patch
});

describe('normalizeStatus', () => {
  it.each([
    ['open', null, 'open', null],
    ['todo', null, 'open', null],
    ['in-progress', null, 'in-progress', null],
    ['in-review', null, 'in-progress', null],
    ['waiting-approval', null, 'in-progress', null],
    ['blocked', null, 'blocked', null],
    ['parked', null, 'blocked', 'parked'],
    ['done', null, 'done', null],
    ['fixed', null, 'done', 'fixed'],
    ['accepted', null, 'done', 'accepted'],
    ['done', 'fixed', 'done', 'fixed'],
    ['blocked', 'parked', 'blocked', 'parked'],
    ['mystery', null, 'open', null],
    ['', null, 'open', null],
    [null, null, 'open', null]
  ] as const)('maps %s / %s to %s / %s', (status, resolution, expected, expectedResolution) => {
    expect(normalizeStatus(status, resolution)).toEqual({ status: expected, resolution: expectedResolution });
  });

  it('keeps an explicit canonical resolution', () => {
    expect(normalizeStatus('done', 'accepted')).toEqual({ status: 'done', resolution: 'accepted' });
    expect(normalizeStatus('blocked', 'parked')).toEqual({ status: 'blocked', resolution: 'parked' });
    expect(normalizeStatus('done', 'mystery')).toEqual({ status: 'done', resolution: null });
  });
});

describe('statusTone', () => {
  it('maps statuses to canonical canonical tones', () => {
    expect(statusTone('open')).toBe('open');
    expect(statusTone('todo')).toBe('open');
    expect(statusTone('waiting-approval')).toBe('in-progress');
    expect(statusTone('accepted')).toBe('done');
    expect(statusTone('fixed')).toBe('done');
    expect(statusTone('parked')).toBe('blocked');
    expect(statusTone('mystery')).toBe('open');
  });
});

describe('previewText', () => {
  it('rewrites attachment image links to absolute file URLs', () => {
    expect(previewText('![shot](attachments/shot.png)', '.wick/docs/issues/001-first')).toBe(
      '![shot](file://.wick/docs/issues/001-first/attachments/shot.png)'
    );
  });
});

describe('fixText', () => {
  it('names the doc path and canonical done/fixed steps', () => {
    const out = fixText('.wick/docs/issues/001-bug/issue.md');
    expect(out).toBe('Fix the issue in .wick/docs/issues/001-bug/issue.md. Read it and view its images with read. When done, set status: done and resolution: fixed in its frontmatter and append a "## Fix notes" section.');
  });
});

describe('acceptDocText', () => {
  it('rewrites status to done and resolution accepted while preserving the body', () => {
    const text = '---\ntitle: Ticket\nstatus: waiting-approval\n---\n\n## Report\n\nbody\n';
    expect(acceptDocText(text)).toBe('---\ntitle: Ticket\nstatus: done\nresolution: accepted\n---\n\n## Report\n\nbody\n');
  });

  it('replaces an existing resolution and inserts missing fields', () => {
    expect(acceptDocText('---\ntitle: T\nstatus: done\nresolution: fixed\n---\nbody')).toBe(
      '---\ntitle: T\nstatus: done\nresolution: accepted\n---\nbody'
    );
    expect(acceptDocText('---\ntitle: T\n---\nbody')).toBe(
      '---\ntitle: T\nstatus: done\nresolution: accepted\n---\nbody'
    );
  });

  it('leaves text without valid frontmatter untouched', () => {
    expect(acceptDocText('---\ntitle: Unclosed\nstatus: waiting-approval')).toBe('---\ntitle: Unclosed\nstatus: waiting-approval');
    expect(acceptDocText('plain body')).toBe('plain body');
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
      'status: done',
      'resolution: fixed',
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

describe('splitFront / joinFront', () => {
  it('splits and rejoins frontmatter without changing bytes', () => {
    const text = '---\ntitle: T\n---\n\nbody\n';
    const { front, body } = splitFront(text);
    expect(front).toBe('---\ntitle: T\n---\n');
    expect(body).toBe('\nbody\n');
    expect(joinFront(front, body)).toBe(text);
  });
});

describe('groupDocs', () => {
  it('groups specs, loose issues, adrs, guides and repo docs in display order', () => {
    const grouped = groupDocs([
      doc({ path: 'README.md', title: 'Readme', kind: 'repo' }),
      doc({ path: '.wick/docs/guides/setup.md', title: 'Setup', kind: 'guide' }),
      doc({ path: '.wick/docs/adr/0001-choice.md', title: 'Choice', kind: 'adr' }),
      doc({ path: '.wick/docs/issues/001-loose/issue.md', title: 'Loose', kind: 'issue' }),
      doc({ path: '.wick/docs/specs/beta/decisions.md', title: 'Beta decisions', kind: 'decisions' }),
      doc({ path: '.wick/docs/specs/alpha/issues/01-first/issue.md', title: 'First', kind: 'issue', spec: 'alpha' }),
      doc({ path: '.wick/docs/specs/alpha/design.md', title: 'Alpha design', kind: 'design', spec: 'alpha' }),
      doc({ path: '.wick/docs/specs/alpha/build-log.md', title: 'Alpha build log', kind: 'note', spec: 'alpha' }),
      doc({ path: '.wick/docs/specs/alpha/decisions.md', title: 'Alpha decisions', kind: 'decisions', spec: 'alpha' }),
      doc({ path: 'docs/guide/docs.md', title: 'Docs guide', kind: 'repo' })
    ]);

    expect(grouped.specs.map((entry) => entry.spec)).toEqual(['alpha', 'beta']);
    expect(grouped.specs[0].docs.map((entry) => entry.path)).toEqual([
      '.wick/docs/specs/alpha/decisions.md',
      '.wick/docs/specs/alpha/design.md',
      '.wick/docs/specs/alpha/build-log.md',
      '.wick/docs/specs/alpha/issues/01-first/issue.md'
    ]);
    expect(grouped.issues.map((entry) => entry.title)).toEqual(['Loose']);
    expect(grouped.adrs.map((entry) => entry.title)).toEqual(['Choice']);
    expect(grouped.guides.map((entry) => entry.title)).toEqual(['Setup']);
    expect(grouped.repo.map((entry) => entry.path)).toEqual(['README.md', 'docs/guide/docs.md']);
  });
});


describe('docTemplate and templateDiagnostics', () => {
  it('maps managed kinds to templates and ignores note/repo kinds', () => {
    expect(docTemplate('decisions')).toBe('decisions');
    expect(docTemplate('design')).toBe('design');
    expect(docTemplate('issue')).toBe('issue');
    expect(docTemplate('adr')).toBe('adr');
    expect(docTemplate('guide')).toBe('guide');
    expect(docTemplate('note')).toBeNull();
    expect(docTemplate('repo')).toBeNull();
    expect(docTemplate(null)).toBeNull();
  });

  const cases = [
    ['decisions', ['Problem', 'Facts', 'Decisions', 'Open questions'], ['Callout', 'DataTable', 'MetricGrid', 'ActionBar'], 'BarChart'],
    ['design', ['Overview', 'The problem', 'Goals', 'Non-goals', 'Open questions', 'Critical user journeys', 'Technical plan', 'Alternatives considered', 'Risks & Limits', 'Detailed implementation plan'], ['Callout', 'DataTable', 'MetricGrid', 'BarChart', 'ActionBar'], 'CodeDiff'],
    ['issue', ['Problem', 'Acceptance', 'Notes'], ['CodeDiff', 'Board', 'Callout', 'DataTable', 'MetricGrid', 'Grill'], 'BarChart'],
    ['adr', [], ['Callout', 'DataTable'], 'MetricGrid'],
    ['guide', ['Overview', 'Usage', 'Example'], ['Callout', 'DataTable', 'MetricGrid', 'ActionBar'], 'BarChart']
  ] as const;

  it.each(cases)('checks required %s sections and allowed components', (template, required, allowed, disallowed) => {
    const headings = required.map((name) => `## ${name}\n\nBody`).join('\n\n');
    expect(templateDiagnostics(`---\ntitle: T\n---\n\n${headings}\n`, template)).toEqual([]);
    const missing = templateDiagnostics('Body only', template);
    expect(missing.filter((item) => item.kind === 'missing-section').map((item) => item.name)).toEqual(required);
    const allowedText = allowed.map((name) => `root = ${name}([])`).join('\n');
    const withAllowed = `${headings}\n\n\`\`\`openui\n${allowedText}\n\`\`\`\n`;
    expect(templateDiagnostics(withAllowed, template)).toEqual([]);
    const disallowedText = `\`\`\`openui\nroot = ${disallowed}([])\n\`\`\``;
    const diagnostics = templateDiagnostics(`${headings}\n\n${disallowedText}\n`, template);
    expect(diagnostics).toEqual([
      {
        kind: 'disallowed-component',
        name: disallowed,
        message: `Component ${disallowed} is not allowed in ${template} docs.`
      }
    ]);
  });

  it('requires only Problem in a loose Issue', () => {
    expect(templateDiagnostics('## Problem\n\nBroken.\n', 'issue', true)).toEqual([]);
    expect(templateDiagnostics('Broken.\n', 'issue', true).map((item) => item.name)).toEqual(['Problem']);
  });

  it('ignores headings inside frontmatter and fenced code and reports unique components', () => {
    const text = [
      '---',
      'title: T',
      '---',
      '',
      '## Problem',
      '',
      '```md',
      '## Facts',
      '```',
      '',
      '```openui',
      'root = BarChart([]) // BarChart("quoted")',
      'child = BarChart([])',
      '```'
    ].join('\n');
    const diagnostics = templateDiagnostics(text, 'decisions');
    expect(diagnostics.filter((item) => item.kind === 'missing-section').map((item) => item.name)).toEqual([
      'Facts',
      'Decisions',
      'Open questions'
    ]);
    expect(diagnostics.filter((item) => item.kind === 'disallowed-component').map((item) => item.name)).toEqual(['BarChart']);
    expect(templateDiagnostics('anything', null)).toEqual([]);
  });

  it('turns an ignored line into a proposed same-line ignore-fix edit', () => {
    const preview = {
      source: '.gitignore',
      line: 2,
      pattern: '*.log',
      affectedPaths: ['a.md', 'b.md'],
      sourceVersion: 'v1',
      sourceText: 'first\n  *.log\nlast\n'
    };
    expect(proposeIgnoreFix(preview)).toEqual({
      before: '  *.log',
      after: '  # wick ignore-fix: *.log',
      edit: 'first\n  # wick ignore-fix: *.log\nlast\n'
    });
  });
});
