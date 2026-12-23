import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import SubagentReport from './SubagentReport.svelte';

describe('SubagentReport', () => {
  it('renders Worker label and omits empty ticketPath', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_w1',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: 'Implemented helper',
        report: 'All tests pass'
      }
    });
    expect(screen.getByText('Worker')).toBeTruthy();
    expect(screen.getByText('Implemented helper')).toBeTruthy();
    expect(container.querySelector('.font-mono')).toBeNull();
  });

  it('renders spec reviewer with ticketPath, error status, and queued route', () => {
    render(SubagentReport, {
      projectId: 'p',
      route: 'pending',
      report: {
        sessionId: 'ses_r1',
        role: 'spec',
        ticketPath: '.scratch/issues/01.md',
        status: 'error',
        summary: 'Spec reviewer failed',
        report: 'Details'
      }
    });
    expect(screen.getByText('Spec reviewer')).toBeTruthy();
    expect(screen.getByText('.scratch/issues/01.md')).toBeTruthy();
    expect(screen.getByText('Sub-agent error')).toBeTruthy();
    expect(screen.getByText('Queued')).toBeTruthy();
  });

  it('renders Scout label and omits empty ticketPath', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_s1',
        role: 'scout',
        ticketPath: '',
        status: 'done',
        summary: 'Mapped routes',
        report: 'Routes live in routes.rs'
      }
    });
    expect(screen.getByText('Scout')).toBeTruthy();
    expect(container.querySelector('.font-mono')).toBeNull();
  });

  it('labels a goldfish report', () => {
    render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: { sessionId: 'ses_g1', role: 'goldfish', ticketPath: '', status: 'done', summary: 'Found gaps', report: 'x' }
    });
    expect(screen.getByText('Goldfish')).toBeTruthy();
  });

  it('labels a standards reviewer report', () => {
    render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: { sessionId: 'ses_s1', role: 'standards', ticketPath: '', status: 'done', summary: 'Checked standards', report: 'x' }
    });
    expect(screen.getByText('Standards reviewer')).toBeTruthy();
  });
});

  it('clamps summary to 2 lines when closed and unclamps when Full report is opened', async () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'injected',
      report: {
        sessionId: 'ses_c1',
        role: 'scout',
        ticketPath: 'tickets/t1.md',
        status: 'done',
        summary: 'Line one summary that is long enough to wrap past two lines on a narrow phone viewport when rendered in the feed.',
        report: '**Detailed** body'
      }
    });
    const summaryEl = screen.getByText(/Line one summary/);
    const toggle = screen.getByText('Full report');
    expect(summaryEl.className).toContain('line-clamp-2');
    expect(toggle.getAttribute('aria-expanded')).toBe('false');

    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(summaryEl.className).not.toContain('line-clamp-2');
    expect(container.querySelector('.md strong')?.textContent).toBe('Detailed');
  });

  it('keeps role, status, and delivery on one non-wrapping first row and failed border intact', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'injected',
      report: {
        sessionId: 'ses_f1',
        role: 'worker',
        ticketPath: 'src/app.ts',
        status: 'error',
        summary: 'Failed',
        report: 'Trace'
      }
    });
    const section = container.querySelector('section')!;
    expect(section.className).toContain('border-status-failed');
    const firstRow = section.firstElementChild!;
    expect(firstRow.className).not.toContain('flex-wrap');
    expect(firstRow.textContent).toContain('Worker');
    expect(firstRow.textContent).toContain('error');
    expect(firstRow.textContent).toContain('Delivered');
    expect(container.querySelectorAll('.text-fg-4')).toHaveLength(0);
  });

  it('renders the Ember structured card surface with session footer and AA-safe tones', () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_ember',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: 'Structured summary',
        report: '**Done**'
      }
    });
    const section = container.querySelector('section')!;
    expect(section.className).toContain('rounded-2xl');
    expect(section.className).toContain('border-status-done/25');
    expect(section.textContent).toContain('ses_ember');
    expect(container.querySelectorAll('.text-fg-4')).toHaveLength(0);
    expect(container.querySelector('.font-mono')).toBeNull();
  });

  it('strips hidden Notify blocks from summary and full report', async () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_n1',
        role: 'worker',
        ticketPath: '',
        status: 'done',
        summary: 'Visible summary.\n\n```openui\nroot = Notify("Ping", "Summary hidden")\n```',
        report: '**Visible report.**\n\n```openui\nroot = Notify("Ping", "Report hidden")\n```'
      }
    });
    expect(container.textContent).toContain('Visible summary.');
    expect(container.textContent).not.toContain('Notify');
    expect(container.textContent).not.toContain('Summary hidden');
    await fireEvent.click(screen.getByText('Full report'));
    expect(container.querySelector('.md strong')?.textContent).toBe('Visible report.');
    expect(container.textContent).not.toContain('Report hidden');
  });

  it('hides summary and full report sections when only a hidden Notify remains', async () => {
    const { container } = render(SubagentReport, {
      projectId: 'p',
      route: 'idle',
      report: {
        sessionId: 'ses_n2',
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
    expect(screen.queryByText('Full report')).toBeNull();
  });
