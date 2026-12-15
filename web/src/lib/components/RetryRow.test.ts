import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import RetryRow from './RetryRow.svelte';

const props = (retry: 'retrying' | 'finished', text: string) => ({ retry, text });

describe('harness retry status row', () => {
  it('renders an elevated recovery card with failing dot, countdown, and retry action', async () => {
    const onretry = vi.fn();
    const view = render(RetryRow, {
      ...props('retrying', 'Retrying (attempt 1/3, waiting 2s)'),
      onretry
    });
    const row = view.getByTestId('retry-row');
    expect(row.getAttribute('data-state')).toBe('retrying');
    expect(row.textContent).toContain('Retrying (attempt 1/3, waiting 2s)');
    expect(row.className).toContain('rounded-xl');
    expect(row.className).toContain('border-status-warn/30');
    expect(row.querySelector('.rounded-2xl')).toBeNull();
    expect(row.querySelector('span')?.className).toContain('bg-status-failed');
    expect(row.textContent).toContain('2s');
    await fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(onretry).toHaveBeenCalledTimes(1);
  });

  it('recolors the same dot when the retry finished', async () => {
    const view = render(RetryRow, props('retrying', 'Retrying (attempt 1/3, waiting 2s)'));
    await view.rerender(props('finished', 'Retry finished'));
    const row = view.getByTestId('retry-row');
    expect(row.getAttribute('data-state')).toBe('finished');
    expect(row.querySelector('span')?.className).toContain('bg-fg-4');
    expect(row.textContent?.trim()).toBe('Retry finished');
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
  });
});
