import { render, screen, within } from '@testing-library/svelte';
import { expect, it } from 'vitest';
import type { BinariesStatus, SystemStatus } from '$lib/api/types';
import StatusSystem from './StatusSystem.svelte';

const SYSTEM: SystemStatus = {
  sampledAt: 1_760_000_000_000,
  host: {
    hostname: 'devbox',
    os: 'linux/x86_64',
    version: '0.0.99',
    uptimeSeconds: 7200
  },
  cpu: { percent: 34.5, cores: 8, loadAvg1: 1.25, loadAvg5: 1.1, loadAvg15: 0.9 },
  memory: {
    usedBytes: 8 * 1024 ** 3,
    totalBytes: 16 * 1024 ** 3,
    percent: 50,
    cachedBytes: 2 * 1024 ** 3,
    availableBytes: 8 * 1024 ** 3,
    swapUsedBytes: 0,
    swapTotalBytes: 2 * 1024 ** 3
  },
  disk: {
    path: '/data',
    usedBytes: 60 * 1024 ** 3,
    totalBytes: 100 * 1024 ** 3,
    availableBytes: 40 * 1024 ** 3,
    percent: 60
  },
  runtime: { activeSessions: 3, workingSessions: 1, archivedSessions: 12 },
  processes: [
    {
      pid: 101,
      name: 'wickd',
      detail: 'daemon · 1 active',
      cpuPercent: 4.2,
      rssBytes: 128 * 1024 ** 2,
      state: 'live'
    },
    {
      pid: 202,
      name: 'agy-proxy',
      detail: 'session s1',
      cpuPercent: 12.1,
      rssBytes: 256 * 1024 ** 2,
      state: 'working'
    }
  ],
  storage: {
    rootPath: '/root/.local/share/wick-loop',
    totalUsedBytes: 512 * 1024 ** 2,
    diskTotalBytes: 100 * 1024 ** 3,
    diskPercent: 0.5,
    segments: [
      { id: 'sessions', label: 'Sessions', bytes: 300 * 1024 ** 2, percent: 58.6, tone: 'blue' },
      { id: 'archives', label: 'Archives', bytes: 212 * 1024 ** 2, percent: 41.4, tone: 'amber' }
    ]
  }
};

const BINARIES: BinariesStatus = {
  checkedAtMs: 1_760_000_100_000,
  binaries: [
    {
      id: 'figcraft',
      name: 'FigCraft',
      path: '/usr/local/bin/figcraft-cli',
      installedVersion: '0.18.1',
      latestVersion: '0.18.1',
      state: 'upToDate'
    },
    {
      id: 'rtk',
      name: 'rtk',
      path: '/usr/local/bin/rtk',
      installedVersion: '1.1.0',
      latestVersion: '1.2.0',
      state: 'outdated'
    }
  ]
};

function renderSystem() {
  return render(StatusSystem, {
    data: SYSTEM,
    binaries: BINARIES,
    ontogglelive: () => {},
    onrefresh: () => {},
    oncheckbinaries: () => {}
  });
}

it('packs CPU, memory and disk into a three-column gauge strip on phones', () => {
  renderSystem();
  const strip = screen.getByTestId('gauge-strip');
  expect(strip.className).toContain('grid-cols-3');
  expect(within(strip).getAllByTestId('gauge-mini')).toHaveLength(3);
  expect(strip.textContent).toContain('CPU');
  expect(strip.textContent).toContain('35%');
  expect(within(strip).getByText('Memory').className).not.toContain('truncate');
});

it('renders processes as two-line rows below md and keeps the table for md+', () => {
  renderSystem();
  const rows = screen.getByTestId('process-rows');
  expect(rows.className).toContain('md:hidden');
  expect(rows.textContent).toContain('wickd');
  expect(rows.textContent).toContain('4.2%');
  expect(rows.textContent).toContain('128 MB');
  expect(rows.textContent).toContain('live');
  expect(screen.getByTestId('process-table').className).toContain('hidden');
});

it('renders external binaries as two-line rows below md', () => {
  renderSystem();
  const rows = screen.getByTestId('binary-rows');
  expect(rows.className).toContain('md:hidden');
  expect(rows.textContent).toContain('FigCraft');
  expect(rows.textContent).toContain('Up to date');
  expect(rows.textContent).toContain('1.1.0 → 1.2.0');
  expect(screen.getByTestId('binary-table').className).toContain('hidden');
});

it('scrolls Status with the screen instead of inside cards', () => {
  renderSystem();
  expect(screen.queryByRole('region', { name: 'Processes' })).toBeNull();
  expect(screen.queryByRole('region', { name: 'Storage' })).toBeNull();
  expect(screen.queryByRole('region', { name: 'External binaries' })).toBeNull();
});
