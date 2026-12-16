import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { expect, it } from 'vitest';
import type { TokenStatus } from '$lib/api/types';
import StatusTokens from './StatusTokens.svelte';

const TOKENS: TokenStatus = {
  month: '2026-11',
  prevMonth: '2026-10',
  nextMonth: '',
  availableMonths: ['2026-11', '2026-10'],
  summary: {
    totalTokens: 1_500_000,
    inputTokens: 200_000,
    outputTokens: 100_000,
    cachedTokens: 1_150_000,
    cacheCreationTokens: 50_000,
    cacheHitPercent: 82.1,
    totalCalls: 140,
    avgLatencyMs: 2400,
    p95LatencyMs: 6200,
    topSinkName: 'bash',
    topSinkTokens: 640_000,
    topSinkSharePercent: 42.7,
    costUsd: 18.5,
    savedUsd: 7.25
  },
  rows: [
    {
      id: 'r1',
      model: 'claude-sonnet-4-5',
      provider: 'anthropic',
      harness: 'claude',
      harnessLabel: 'Claude',
      projectId: 'p1',
      projectName: 'wick-loop',
      calls: 100,
      inputTokens: 120_000,
      outputTokens: 60_000,
      cachedTokens: 900_000,
      cacheCreationTokens: 20_000,
      totalTokens: 1_100_000,
      cacheHitPercent: 84.2,
      totalLatencyMs: 250_000,
      avgLatencyMs: 2500,
      p95LatencyMs: 6200,
      costUsd: 12.34,
      savedUsd: 5
    },
    {
      id: 'r2',
      model: 'gemini-3.8-flash',
      provider: 'google',
      harness: 'agy',
      harnessLabel: 'Antigravity',
      projectId: 'p2',
      projectName: 'sandbox',
      calls: 40,
      inputTokens: 80_000,
      outputTokens: 40_000,
      cachedTokens: 250_000,
      cacheCreationTokens: 30_000,
      totalTokens: 400_000,
      cacheHitPercent: 69.4,
      totalLatencyMs: 86_000,
      avgLatencyMs: 2150,
      p95LatencyMs: 4100
    }
  ],
  sinks: [{ name: 'bash', category: 'tool', tokens: 640_000, sharePercent: 42.7, calls: 55 }]
};

function renderTokens() {
  return render(StatusTokens, {
    data: TOKENS,
    onmonthchange: () => {},
    onrefresh: () => {}
  });
}

it('keeps the month switch and icon-only actions on one phone row', () => {
  const { container } = renderTokens();
  const bar = container.querySelector('[data-testid="token-month-bar"]');
  expect(bar?.className).toContain('flex-nowrap');
  expect(screen.getByRole('button', { name: 'Refresh' }).className).toContain('size-9');
  expect(screen.getByRole('button', { name: 'Export CSV' }).className).toContain('size-9');
});

it('collapses the filter selects behind one 44px toggle on phones', async () => {
  renderTokens();
  const toggle = screen.getByRole('button', { name: /Filters/ });
  expect(toggle.className).toContain('min-h-11');
  const panel = document.getElementById('token-filters');
  expect(panel?.className).toContain('hidden');
  await fireEvent.click(toggle);
  expect(toggle.getAttribute('aria-expanded')).toBe('true');
  expect(panel?.className).not.toContain('hidden');
});

it('lists rows as phone cards with a three-column metric row and a project breakdown', async () => {
  renderTokens();
  const cards = screen.getByTestId('token-cards');
  expect(cards.className).toContain('md:hidden');
  expect(cards.textContent).toContain('claude-sonnet-4-5');
  expect(cards.textContent).toContain('Claude');
  expect(cards.textContent).toContain('1.10M');
  expect(cards.textContent).toContain('100%');
  expect(cards.textContent).toContain('2.50s');
  expect(cards.textContent).toContain('100 calls');
  expect(cards.textContent).not.toContain('Cached');
  await fireEvent.click(within(cards).getAllByRole('button')[0]);
  expect(cards.textContent).toContain('Project');
  expect(cards.textContent).toContain('wick-loop');
  expect(cards.textContent).toContain('Cached');
});

it('hides the wide ledger table on phones', () => {
  const { container } = renderTokens();
  const table = container.querySelector('table');
  expect(table?.closest('[data-testid="token-table"]')?.className).toContain('hidden');
});
it('shows real USD cost and saved KPIs plus a cost column and unpriced dash', () => {
  const { container } = renderTokens();
  const cards = screen.getByTestId('token-cards');
  expect(cards.textContent).toContain('Cost');
  expect(cards.textContent).toContain('$12.34');
  expect(cards.textContent).toContain('Saved');
  expect(cards.textContent).toContain('$5.00');
  expect(container.textContent).toContain('$18.50');
  expect(container.textContent).toContain('saved $7.25');
  const table = screen.getByTestId('token-table');
  expect(table.textContent).toContain('Cost');
  expect(table.textContent).toContain('$12.34');
  expect(table.textContent).toContain('—');
});
