import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import DocStatusBadge from './DocStatusBadge.svelte';

describe('DocStatusBadge', () => {
  it.each([
    ['open', undefined, 'open', 'text-status-paused'],
    ['todo', undefined, 'open', 'text-status-paused'],
    ['in-progress', undefined, 'in-progress', 'text-status-needs'],
    ['in-review', undefined, 'in-progress', 'text-status-needs'],
    ['blocked', undefined, 'blocked', 'text-status-failed'],
    ['parked', undefined, 'blocked', 'text-status-failed'],
    ['done', undefined, 'done', 'text-status-done'],
    ['fixed', undefined, 'done', 'text-status-done'],
    ['accepted', undefined, 'done', 'text-status-done']
  ] as const)('renders %s as %s with the %s tone', (status, resolution, label, tone) => {
    render(DocStatusBadge, { status, resolution });
    const badge = screen.getByTestId('doc-status-badge');
    expect(badge.textContent?.trim()).toBe(label);
    expect(badge.className).toContain(tone);
    expect(badge.dataset.status).toBe(label);
  });

  it('shows canonical resolution separately when present', () => {
    render(DocStatusBadge, { status: 'accepted' });
    expect(screen.getByTestId('doc-resolution-badge').textContent?.trim()).toBe('accepted');
    expect(screen.getByTestId('doc-resolution-badge').className).toContain('text-status-working');
  });

  it('renders fixed and parked resolutions', () => {
    const fixed = render(DocStatusBadge, { status: 'done', resolution: 'fixed' });
    expect(fixed.getByTestId('doc-resolution-badge').textContent?.trim()).toBe('fixed');
    expect(fixed.getByTestId('doc-resolution-badge').className).toContain('text-status-done');
    fixed.unmount();
    const parked = render(DocStatusBadge, { status: 'parked' });
    expect(parked.getByTestId('doc-resolution-badge').textContent?.trim()).toBe('parked');
    expect(parked.getByTestId('doc-resolution-badge').className).toContain('text-status-paused');
  });

  it('renders no resolution badge for plain done or open docs', () => {
    render(DocStatusBadge, { status: 'done' });
    expect(screen.queryByTestId('doc-resolution-badge')).toBeNull();
  });

  it('renders an unknown status as open', () => {
    render(DocStatusBadge, { status: 'mystery' });
    const badge = screen.getByTestId('doc-status-badge');
    expect(badge.textContent?.trim()).toBe('open');
    expect(badge.className).toContain('text-status-paused');
    expect(badge.dataset.status).toBe('open');
  });
});
