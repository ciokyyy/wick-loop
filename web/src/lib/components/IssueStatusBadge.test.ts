import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import IssueStatusBadge from './IssueStatusBadge.svelte';

describe('IssueStatusBadge', () => {
  it.each([
    ['open', 'open', 'text-status-paused'],
    ['waiting-approval', 'waiting-approval', 'text-status-needs'],
    ['accepted', 'accepted', 'text-status-working'],
    ['fixed', 'fixed', 'text-status-done']
  ] as const)('renders %s with the %s tone', (status, label, tone) => {
    render(IssueStatusBadge, { status });
    const badge = screen.getByTestId('issue-status-badge');
    expect(badge.textContent?.trim()).toBe(label);
    expect(badge.className).toContain(tone);
  });

  it('renders an unknown status as open', () => {
    render(IssueStatusBadge, { status: 'mystery' });
    const badge = screen.getByTestId('issue-status-badge');
    expect(badge.textContent?.trim()).toBe('open');
    expect(badge.className).toContain('text-status-paused');
    expect(badge.dataset.status).toBe('open');
  });
});
