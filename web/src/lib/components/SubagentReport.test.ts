import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import type { FeedItem } from '$lib/feed';
import SubagentReport from './SubagentReport.svelte';

const item = (overrides: Partial<FeedItem> = {}): FeedItem => ({
  id: 'r1',
  kind: 'steer',
  route: 'injected',
  report: {
    sessionId: 'ses_child',
    role: 'worker',
    ticketPath: '',
    status: 'done',
    summary: 'Implemented helper',
    report: '**Done** details'
  },
  ...overrides
});

describe('SubagentReport', () => {
  it('renders a compact standalone row with child title, lowercase role chip, and clean copy surface', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_w1',
        title: 'Fix the retry budget',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: 'Implemented helper',
        report: 'All tests pass'
      }
    });
    const card = container.querySelector('section[aria-label="Report card"]')!;
    expect(card.className).toContain('rounded-xl');
    expect(card.className).not.toContain('border-status-failed');
    expect(screen.getByRole('link', { name: 'Fix the retry budget' }).getAttribute('href')).toContain('ses_w1');
    expect(screen.getByText('worker')).toBeTruthy();
    expect(container.textContent).not.toContain('Sub-agent report');
    expect(container.textContent).not.toContain('Delivered');
    expect(container.textContent).not.toContain('ses_w1');
    expect(screen.queryByText('Implemented helper')).toBeNull();
    expect(screen.queryByText('Queued')).toBeNull();
  });

  it('falls back to Subagent when the child title is absent or blank', () => {
    render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: { sessionId: 'ses_s1', title: '   ', role: 'scout', ticketPath: '', status: 'done', summary: '', report: 'x' }
    });
    const link = screen.getByRole('link', { name: 'Subagent' });
    expect(link.getAttribute('href')).toContain('ses_s1');
    expect(screen.getByText('scout')).toBeTruthy();
  });

  it('shows Queued only for a pending route and marks an error row', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'pending',
      report: {
        sessionId: 'ses_r1',
        title: 'Spec: reports',
        role: 'spec',
        ticketPath: '.scratch/issues/01.md',
        status: 'error',
        summary: 'Spec reviewer failed',
        report: 'Details'
      }
    });
    expect(screen.getByText('Queued')).toBeTruthy();
    expect(screen.getByText('spec')).toBeTruthy();
    expect(screen.queryByText('Delivered')).toBeNull();
    expect(container.querySelector('section')!.className).toContain('border-status-failed');
  });

  it('labels every supported role with a lowercase chip', () => {
    for (const role of ['worker', 'scout', 'spec', 'standards', 'design', 'goldfish']) {
      const { unmount } = render(SubagentReport, {
        projectId: 'p',
        route: 'injected',
        report: { sessionId: `ses_${role}`, title: `Task ${role}`, role, ticketPath: '', status: 'done', summary: '', report: 'x' }
      });
      expect(screen.getByText(role)).toBeTruthy();
      unmount();
    }
  });

  it('expands the full report with summary, ticket path, and markdown details', async () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'injected',
      report: {
        sessionId: 'ses_c1',
        title: 'Audit routes',
        role: 'design',
        ticketPath: 'tickets/t1.md',
        status: 'done',
        summary: 'Line one summary that is long enough to wrap past two lines on a narrow phone viewport when rendered in the feed.',
        report: '**Detailed** body'
      }
    });
    const toggle = screen.getByRole('button', { name: /Full report/i });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByText(/Line one summary/)).toBeNull();

    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText(/Line one summary/)).toBeTruthy();
    expect(container.textContent).toContain('tickets/t1.md');
    expect(container.querySelector('.md strong')?.textContent).toBe('Detailed');
  });

  it('groups a batch into one compact card with header counts and independent row toggles', async () => {
    const items = [
      item({ id: 'a', route: 'injected', report: { sessionId: 'ses_a', title: 'Audit recover', role: 'scout', ticketPath: '', status: 'done', summary: 'Found callers', report: 'Body A' } }),
      item({ id: 'b', route: 'pending', report: { sessionId: 'ses_b', title: 'Fix recover', role: 'worker', ticketPath: '', status: 'done', summary: 'Patched', report: 'Body B' } }),
      item({ id: 'c', route: 'injected', report: { sessionId: 'ses_c', title: 'Review recover', role: 'spec', ticketPath: '', status: 'error', summary: 'Failed', report: 'Body C' } })
    ];
    const { container } = render(SubagentReport, { projectId: 'p', batch: 'fleet', items });
    const card = container.querySelector('section[aria-label="Batch report"]')!;
    expect(card.className).toContain('rounded-xl');
    expect(card.textContent).toContain('Batch fleet · 2/3 done');
    const failed = screen.getByText('· 1 failed');
    expect(failed.className).toContain('text-status-failed');
    expect(screen.getByRole('link', { name: 'Audit recover' }).getAttribute('href')).toContain('ses_a');
    expect(screen.getByRole('link', { name: 'Fix recover' }).getAttribute('href')).toContain('ses_b');
    expect(screen.getByRole('link', { name: 'Review recover' }).getAttribute('href')).toContain('ses_c');
    expect(screen.getByText('Queued')).toBeTruthy();
    expect(screen.getByText('scout')).toBeTruthy();
    expect(screen.getByText('worker')).toBeTruthy();
    expect(screen.getByText('spec')).toBeTruthy();

    const toggles = screen.getAllByRole('button', { name: /Full report/i });
    expect(toggles).toHaveLength(3);
    await fireEvent.click(toggles[1]);
    expect(toggles[1].getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText('Patched')).toBeTruthy();
    expect(container.querySelectorAll('.md')).toHaveLength(1);
    expect(container.querySelector('.md')?.textContent).toContain('Body B');
    expect(screen.queryByText('Found callers')).toBeNull();
  });

  it('omits the failed header count when every batch member succeeded', () => {
    const items = [
      item({ id: 'a', report: { sessionId: 'ses_a', title: 'One', role: 'worker', ticketPath: '', status: 'done', summary: '', report: 'A' } }),
      item({ id: 'b', report: { sessionId: 'ses_b', title: 'Two', role: 'scout', ticketPath: '', status: 'done', summary: '', report: 'B' } })
    ];
    const { container } = render(SubagentReport, { projectId: 'p', batch: 'solo-batch', items });
    expect(container.textContent).toContain('Batch solo-batch · 2/2 done');
    expect(container.textContent).not.toContain('failed');
  });

  it('strips hidden Notify blocks from summary and full report', async () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'injected',
      report: {
        sessionId: 'ses_n1',
        title: 'Worker task',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: 'Visible summary.\n\n```openui\nroot = Notify("Ping", "Summary hidden")\n```',
        report: '**Visible report.**\n\n```openui\nroot = Notify("Ping", "Report hidden")\n```'
      }
    });
    expect(container.textContent).not.toContain('Notify');
    await fireEvent.click(screen.getByRole('button', { name: /Full report/i }));
    expect(container.textContent).toContain('Visible summary.');
    expect(container.querySelector('.md strong')?.textContent).toBe('Visible report.');
    expect(container.textContent).not.toContain('Summary hidden');
    expect(container.textContent).not.toContain('Report hidden');
  });

  it('hides the full report toggle when only a hidden Notify remains', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'injected',
      report: {
        sessionId: 'ses_n2',
        title: 'Quiet worker',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: '```openui\nroot = Notify("Ping", "Only summary")\n```',
        report: '```openui\nroot = Notify("Ping", "Only report")\n```'
      }
    });
    expect(container.textContent).not.toContain('Notify');
    expect(container.textContent).not.toContain('Only summary');
    expect(container.textContent).not.toContain('Only report');
    expect(screen.queryByRole('button', { name: /Full report/i })).toBeNull();
  });
  it('counts non-done statuses as failed and expands a ticket-path-only report', async () => {
    const items = [
      item({ id: 'a', report: { sessionId: 'ses_a', title: 'Timed', role: 'worker', ticketPath: 't.md', status: 'timed_out', summary: '', report: '' } }),
      item({ id: 'b', report: { sessionId: 'ses_b', title: 'Blocked', role: 'worker', ticketPath: '', status: 'blocked', summary: 'Blocked details', report: '' } })
    ];
    const { container } = render(SubagentReport, { projectId: 'p', batch: 'slow', items });
    expect(container.textContent).toContain('Batch slow · 0/2 done');
    expect(screen.getByText('· 2 failed')).toBeTruthy();
    const toggles = screen.getAllByRole('button', { name: /Full report/i });
    expect(toggles).toHaveLength(2);
    await fireEvent.click(toggles[0]);
    expect(screen.getByText('t.md')).toBeTruthy();
  });
});
