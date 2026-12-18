import { describe, expect, it, vi } from 'vitest';
import { MAX_BAKED_BYTES, acceptIssueText, appendGrillAnswers, arrowHead, bakeSize, circleFromDrag, drawMarks, fixText, previewText, wickslateEmbedUrl, type Mark } from './issues';

const near = (value: number, expected: number) => expect(value).toBeCloseTo(expected, 5);

describe('mark geometry', () => {
  it('builds a circle mark from a drag box, including a reverse drag', () => {
    expect(circleFromDrag({ x: 10, y: 20 }, { x: 30, y: 60 })).toEqual({ kind: 'circle', x: 10, y: 20, rx: 20, ry: 40 });
    expect(circleFromDrag({ x: 30, y: 60 }, { x: 10, y: 20 })).toEqual({ kind: 'circle', x: 10, y: 20, rx: 20, ry: 40 });
  });

  it('computes the two arrow head points behind the tip', () => {
    const head = arrowHead({ x: 0, y: 0 }, { x: 100, y: 0 });
    near(head.left.x, 100 - 14 * Math.cos(Math.PI / 6));
    near(head.left.y, 7);
    near(head.right.x, 100 - 14 * Math.cos(Math.PI / 6));
    near(head.right.y, -7);
  });
});

describe('drawMarks', () => {
  const recorder = () => {
    const calls: unknown[][] = [];
    const ctx = {
      beginPath: () => calls.push(['beginPath']),
      ellipse: (...args: unknown[]) => calls.push(['ellipse', ...args]),
      moveTo: (...args: unknown[]) => calls.push(['moveTo', ...args]),
      lineTo: (...args: unknown[]) => calls.push(['lineTo', ...args]),
      stroke: () => calls.push(['stroke'])
    };
    return { ctx: ctx as unknown as CanvasRenderingContext2D, calls };
  };

  it('draws circles, arrows and freehand strokes', () => {
    const { ctx, calls } = recorder();
    const marks: Mark[] = [
      { kind: 'circle', x: 10, y: 20, rx: 5, ry: 8 },
      { kind: 'arrow', from: { x: 0, y: 0 }, to: { x: 10, y: 0 } },
      { kind: 'free', points: [{ x: 1, y: 2 }, { x: 3, y: 4 }, { x: 5, y: 6 }] }
    ];
    drawMarks(ctx, marks);
    expect(calls).toContainEqual(['ellipse', 15, 28, 5, 8, 0, 0, Math.PI * 2]);
    expect(calls).toContainEqual(['moveTo', 0, 0]);
    expect(calls).toContainEqual(['lineTo', 10, 0]);
    expect(calls).toContainEqual(['moveTo', 1, 2]);
    expect(calls).toContainEqual(['lineTo', 3, 4]);
    expect(calls).toContainEqual(['lineTo', 5, 6]);
    expect(calls.filter((c) => c[0] === 'stroke')).toHaveLength(3);
  });
});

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

describe('bakeSize', () => {
  const blob = (size: number) => ({ size }) as Blob;

  it('returns the first blob when it already fits', async () => {
    const encode = vi.fn(async () => blob(1024));
    await expect(bakeSize(encode)).resolves.toEqual({ blob: blob(1024), scale: 1 });
    expect(encode).toHaveBeenCalledTimes(1);
  });

  it('scales by 0.75 up to four times until the PNG fits', async () => {
    const sizes = [MAX_BAKED_BYTES + 1, MAX_BAKED_BYTES + 1, 10];
    const encode = vi.fn(async (_scale: number) => blob(sizes[encode.mock.calls.length - 1]));
    const result = await bakeSize(encode);
    expect(encode.mock.calls.map((c) => c[0])).toEqual([1, 0.75, 0.5625]);
    expect(result.blob.size).toBe(10);
    expect(result.scale).toBe(0.5625);
  });

  it('refuses after four downscales when still too large', async () => {
    const encode = vi.fn(async () => blob(MAX_BAKED_BYTES + 1));
    await expect(bakeSize(encode)).rejects.toThrow(/too large/i);
    expect(encode).toHaveBeenCalledTimes(5);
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
