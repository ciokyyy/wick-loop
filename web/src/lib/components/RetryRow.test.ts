import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import RetryRow from './RetryRow.svelte';

const props = (retry: 'retrying' | 'finished', text: string) => ({
  retry,
  text,
  detail: 'stream was interrupted: upstream error: error decoding response body',
  progress: '1/3 · 2s'
});

describe('combined recovery card', () => {
  it('combines the interruption, retry progress and action in one card', async () => {
    const onretry = vi.fn();
    const view = render(RetryRow, { ...props('retrying', 'Retrying (attempt 1/3, waiting 2s)'), onretry });
    const row = view.getByTestId('retry-row');
    expect(row.getAttribute('data-state')).toBe('retrying');
    expect(row.className).toContain('rounded-xl');
    expect(row.className).toContain('border-status-failed/25');
    expect(row.textContent).toContain('Stream interrupted');
    expect(row.textContent).toContain('upstream error: error decoding response body');
    expect(row.textContent).not.toContain('stream was interrupted:');
    expect(row.textContent).toContain('Retrying 1/3 · 2s');
    await fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(onretry).toHaveBeenCalledTimes(1);
  });

  it('updates the same card to a checked retried state and keeps the detail', async () => {
    const view = render(RetryRow, props('retrying', 'Retrying (attempt 1/3, waiting 2s)'));
    await view.rerender(props('finished', 'Retry finished'));
    const row = view.getByTestId('retry-row');
    expect(row.getAttribute('data-state')).toBe('finished');
    expect(row.textContent).toContain('Stream interrupted');
    expect(row.textContent).toContain('upstream error: error decoding response body');
    expect(row.textContent).toContain('Retried 1/3 · 2s');
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
  });
});
