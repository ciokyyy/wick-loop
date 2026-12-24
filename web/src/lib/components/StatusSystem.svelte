<script lang="ts">
  import type { BinariesStatus, ExternalBinaryState, SystemStatus } from '$lib/api/types';
  import { formatBytes, formatUptime, meterTextTone, ringStrokeColor } from '$lib/status';
  import { Meter, MeterIndicator, MeterTrack } from '@ui-sdk/svelte/meter';
  import ScrollList from './ui/scroll-list.svelte';
  let {
    data,
    loading = false,
    live = true,
    error = '',
    binaries = null,
    binariesLoading = false,
    binariesError = '',
    ontogglelive,
    onrefresh,
    oncheckbinaries
  }: {
    data: SystemStatus | null;
    loading?: boolean;
    live?: boolean;
    error?: string;
    binaries?: BinariesStatus | null;
    binariesLoading?: boolean;
    binariesError?: string;
    ontogglelive: () => void;
    onrefresh: () => void;
    oncheckbinaries: () => void;
  } = $props();

  const R = 22;
  const C = 2 * Math.PI * R;

  const cards = $derived(data ? [
    {
      label: 'CPU',
      percent: Math.min(100, Math.max(0, data.cpu.percent)),
      primary: `${data.cpu.percent.toFixed(1)}%`,
      detail: `${data.cpu.cores} cores · load ${data.cpu.loadAvg1.toFixed(2)}`,
      short: `${data.cpu.cores} cores`
    },
    {
      label: 'Memory',
      percent: Math.min(100, Math.max(0, data.memory.percent)),
      primary: `${formatBytes(data.memory.usedBytes)} / ${formatBytes(data.memory.totalBytes)}`,
      detail: `${formatBytes(data.memory.availableBytes)} avail · ${formatBytes(data.memory.cachedBytes)} cache`,
      short: `${formatBytes(data.memory.usedBytes)} used`
    },
    {
      label: 'Disk',
      percent: Math.min(100, Math.max(0, data.disk.percent)),
      primary: `${formatBytes(data.disk.usedBytes)} / ${formatBytes(data.disk.totalBytes)}`,
      detail: `${formatBytes(data.disk.availableBytes)} free`,
      short: `${formatBytes(data.disk.availableBytes)} free`
    }
  ] : []);

  const segmentColor: Record<string, string> = {
    accent: 'var(--accent-global)',
    needs: 'var(--status-needs)',
    done: 'var(--status-done)',
    muted: 'var(--fg-4)'
  };

  function stateBadgeClass(state: string): string {
    const s = state.toLowerCase();
    if (s === 'working' || s === 'live') return 'bg-status-working/10 text-status-working border-status-working/30';
    if (s === 'running' || s === 'healthy') return 'bg-status-done/10 text-status-done border-status-done/30';
    return 'bg-surface-3 text-fg-3 border-border';
  }
  const binaryLabels: Record<ExternalBinaryState, string> = {
    upToDate: 'Up to date',
    outdated: 'Update available',
    missing: 'Missing',
    error: 'Error'
  };

  function binaryBadgeClass(state: ExternalBinaryState): string {
    if (state === 'upToDate') return 'bg-status-done/10 text-status-done border-status-done/30';
    if (state === 'outdated') return 'bg-status-needs/10 text-status-needs border-status-needs/30';
    if (state === 'error') return 'bg-status-failed/10 text-status-failed border-status-failed/30';
    return 'bg-surface-3 text-fg-3 border-border';
  }
</script>

<div class="flex flex-col gap-6">
  {#if !data && !error}
    <div class="flex flex-col gap-3" role="status" aria-label="Loading system metrics">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="live-shimmer h-3 w-56 rounded bg-surface-2 sm:w-72"></span>
        <span class="live-shimmer h-8 w-36 rounded-lg bg-surface-2"></span>
      </div>
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {#each [0, 1, 2] as card (card)}
          <div class="flex items-center gap-3.5 rounded-2xl border border-border/80 bg-surface-1/85 p-3.5 shadow-card">
            <span class="live-shimmer h-14 w-14 shrink-0 rounded-full bg-surface-2"></span>
            <div class="flex min-w-0 flex-1 flex-col gap-2">
              <span class="live-shimmer h-3 w-14 rounded bg-surface-3"></span>
              <span class="live-shimmer h-4 w-28 rounded bg-surface-3"></span>
              <span class="live-shimmer h-3 w-32 rounded bg-surface-3"></span>
            </div>
          </div>
        {/each}
      </div>
      <div class="skeleton-shimmer h-40 rounded-2xl border border-border/80 bg-surface-1/85 shadow-card"></div>
      <span class="sr-only">Loading system status…</span>
    </div>
  {/if}
  {#if data}
  <div class="flex flex-wrap items-center justify-between gap-2">
    <span class="text-[13px] text-fg-3 tabular-nums">
      {data.host.hostname} · {data.host.os} · v{data.host.version} · up {formatUptime(data.host.uptimeSeconds)}
    </span>
    <div class="flex items-center gap-2">
      <button
        type="button"
        class="ui-press inline-flex h-8 max-sm:min-h-11 items-center gap-1.5 rounded-lg border px-2.5 text-[13px] font-medium transition-colors {live
          ? 'border-status-done/30 bg-status-done/10 text-status-done'
          : 'border-border bg-surface-2 text-fg-3 hover:text-fg-1'}"
        aria-pressed={live}
        onclick={ontogglelive}
      >
        <span class="h-1.5 w-1.5 rounded-full {live ? 'bg-status-done' : 'bg-fg-3'}"></span>
        {live ? 'Live · 5s' : 'Paused'}
      </button>
      <button
        type="button"
        class="btn ui-press h-8 shrink-0 px-3 text-[13px]"
        disabled={loading}
        onclick={onrefresh}
      >
        {loading ? 'Refreshing…' : 'Refresh'}
      </button>
    </div>
  </div>

  <div data-testid="gauge-strip" class="grid grid-cols-3 gap-3">
    {#each cards as card (card.label)}
      <div
        class="flex min-w-0 flex-col overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:flex-row md:items-center md:gap-3.5 md:p-4"
      >
        <div class="relative hidden h-14 w-14 shrink-0 place-items-center md:grid">
          <svg viewBox="0 0 56 56" class="h-14 w-14 -rotate-90" aria-hidden="true">
            <circle cx="28" cy="28" r={R} fill="none" stroke="var(--surface-3)" stroke-width="4.5" />
            <circle
              cx="28"
              cy="28"
              r={R}
              fill="none"
              stroke={ringStrokeColor(card.percent)}
              stroke-width="4.5"
              stroke-linecap="round"
              stroke-dasharray={C}
              stroke-dashoffset={C * (1 - card.percent / 100)}
              style="transition: stroke-dashoffset var(--dur-base) var(--ease-out-expo), stroke var(--dur-fast) var(--ease-out-expo)"
            />
          </svg>
        </div>
        <div class="min-w-0 flex-1">
          <div class="flex items-baseline justify-between gap-2 md:block">
            <div class="truncate text-[12px] font-semibold text-fg-1 md:text-[13px]">{card.label}</div>
            <div class="text-[15px] font-semibold tabular-nums {meterTextTone(card.percent)} md:hidden">
              {Math.round(card.percent)}%
            </div>
          </div>
          <Meter
            value={card.percent}
            min={0}
            max={100}
            aria-label={`${card.label} usage`}
            data-testid="gauge-mini"
            class="mt-1 block md:hidden"
          >
            <MeterTrack class="h-1 w-full overflow-hidden rounded-full bg-surface-3">
              <MeterIndicator
            class="h-full rounded-full transition-[width] duration-[var(--dur-base)] ease-[var(--ease-out-expo)]"
                style="background: {ringStrokeColor(card.percent)}"
              />
            </MeterTrack>
          </Meter>
          <div class="mt-1 truncate text-[11px] text-fg-3 tabular-nums md:hidden">{card.short}</div>
          <div class="hidden truncate text-[13px] font-medium text-fg-2 tabular-nums md:block">
            {card.primary}
          </div>
          <div class="hidden truncate text-[12px] text-fg-3 tabular-nums md:block">{card.detail}</div>
        </div>
      </div>
    {/each}
  </div>
  <div class="overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b border-border/70 px-4 py-3 sm:px-6">
      <h2 class="text-[14px] font-semibold text-fg-1">Processes & runtime</h2>
      <span class="text-[13px] text-fg-3 tabular-nums">
        {data.runtime.activeSessions} active · {data.runtime.workingSessions} working · {data.runtime.archivedSessions} archived
      </span>
    </div>
    <ScrollList label="Processes" maxHeight="max-h-[260px]">
      <div data-testid="process-rows" class="divide-y divide-border/70 md:hidden">
        {#each data.processes as proc (proc.pid > 0 ? `${proc.pid}-${proc.name}` : proc.name)}
          <div class="flex flex-col gap-1 px-4 py-3">
            <div class="flex items-center justify-between gap-2">
              <span class="truncate text-[13px] font-medium text-fg-1">
                {proc.name}
                {#if proc.pid > 0}
                  <span class="ml-1.5 text-[12px] font-normal text-fg-3 tabular-nums">#{proc.pid}</span>
                {/if}
              </span>
              <span class="inline-flex shrink-0 items-center rounded-full border px-2 py-0.5 text-[12px] font-medium capitalize {stateBadgeClass(proc.state)}">
                {proc.state}
              </span>
            </div>
            <div class="flex min-w-0 items-center gap-2 text-[12px] text-fg-3 tabular-nums">
              <span class="min-w-0 truncate">{proc.detail}</span>
              <span class="ml-auto shrink-0">{proc.cpuPercent.toFixed(1)}%</span>
              <span class="shrink-0">{formatBytes(proc.rssBytes)}</span>
            </div>
          </div>
        {/each}
      </div>
    </ScrollList>
    <ScrollList label="Processes" maxHeight="max-h-[260px]" horizontal>
      <div
        data-testid="process-table"
        class="hidden overflow-x-auto [mask-image:linear-gradient(to_right,#000_0,#000_calc(100%_-_24px),transparent)] md:block md:[mask-image:none]"
      >
        <table class="w-full border-collapse text-left">
          <thead>
            <tr class="border-b border-border bg-surface-0 text-[12px] font-medium text-fg-3">
              <th class="sticky left-0 z-10 whitespace-nowrap border-r border-border bg-surface-0 px-3.5 py-2 lg:static lg:border-r-0">Process</th>
              <th class="px-3 py-2">Detail</th>
              <th class="px-3 py-2 text-right">CPU</th>
              <th class="px-3 py-2 text-right">RAM</th>
              <th class="px-3.5 py-2 text-right">State</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-border/70 text-[13px]">
            {#each data.processes as proc (proc.pid > 0 ? `${proc.pid}-${proc.name}` : proc.name)}
              <tr class="hover:bg-surface-3/40">
                <td class="sticky left-0 z-10 whitespace-nowrap border-r border-border bg-surface-2 px-3.5 py-2 font-medium text-fg-1 lg:static lg:border-r-0">
                  {proc.name}
                  {#if proc.pid > 0}
                    <span class="ml-1.5 text-[12px] font-normal text-fg-3 tabular-nums">#{proc.pid}</span>
                  {/if}
                </td>
                <td class="max-w-[260px] truncate px-3 py-2 text-fg-3">{proc.detail}</td>
                <td class="whitespace-nowrap px-3 py-2 text-right text-fg-2 tabular-nums">{proc.cpuPercent.toFixed(1)}%</td>
                <td class="whitespace-nowrap px-3 py-2 text-right text-fg-2 tabular-nums">{formatBytes(proc.rssBytes)}</td>
                <td class="px-3.5 py-2 text-right">
                  <span class="inline-flex items-center rounded-full border px-2 py-0.5 text-[12px] font-medium capitalize {stateBadgeClass(proc.state)}">
                    {proc.state}
                  </span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </ScrollList>
  </div>

  <div class="flex flex-col gap-4 rounded-2xl border border-border/80 bg-surface-1/85 p-4 sm:p-6 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="truncate text-[13px] font-medium text-fg-1" title={data.storage.rootPath}>
        Data root · <span class="font-normal text-fg-3">{data.storage.rootPath}</span>
      </span>
      {#if data.storage.segments.length}
        <span class="shrink-0 whitespace-nowrap text-[13px] text-fg-2 tabular-nums">
          {formatBytes(data.storage.totalUsedBytes)} · {data.storage.diskPercent.toFixed(1)}% of {formatBytes(data.storage.diskTotalBytes)}
        </span>
      {:else}
        <span class="flex items-center gap-1.5 text-[13px] text-fg-3">
          <span class="h-1.5 w-1.5 rounded-full bg-status-working"></span>
          Measuring…
        </span>
      {/if}
    </div>
    {#if data.storage.segments.length}
    <div class="flex h-2 w-full overflow-hidden rounded-full bg-surface-3">
      {#each data.storage.segments as seg (seg.id)}
        {#if seg.percent > 0}
          <div
            class="h-full"
            style:width="{Math.max(1.5, seg.percent)}%"
            style:background={segmentColor[seg.tone] ?? 'var(--fg-4)'}
            title="{seg.label}: {formatBytes(seg.bytes)} ({seg.percent.toFixed(1)}%)"
          ></div>
        {/if}
      {/each}
    </div>
    <ScrollList label="Storage" maxHeight="max-h-[260px]">
      <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {#each data.storage.segments as seg (seg.id)}
          <div class="flex items-center gap-2 text-[12px]">
            <span
              class="h-2 w-2 shrink-0 rounded-full"
              style:background={segmentColor[seg.tone] ?? 'var(--fg-4)'}
            ></span>
            <span class="truncate text-fg-3">{seg.label}</span>
            <span class="ml-auto shrink-0 whitespace-nowrap font-medium text-fg-2 tabular-nums"
              >{formatBytes(seg.bytes)}</span>
          </div>
        {/each}
      </div>
    </ScrollList>
    {:else}
    <div class="skeleton-shimmer h-2 w-full rounded-full bg-surface-3"></div>
    <p class="text-[12px] text-fg-3">
      Sizes appear once the first data root scan finishes — the page stays responsive while it runs.
    </p>
    {/if}
  </div>
  {/if}

  <div class="overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b border-border/70 px-4 py-3 sm:px-6">
      <div class="flex flex-wrap items-baseline gap-2">
        <h2 class="text-[14px] font-semibold text-fg-1">External binaries</h2>
        {#if binaries}
          <span class="text-[12px] text-fg-3 tabular-nums">
            checked {new Date(binaries.checkedAtMs).toLocaleTimeString()}
          </span>
        {/if}
      <button
        type="button"
        class="btn ui-press h-8 shrink-0 px-3 text-[13px]"
        disabled={binariesLoading}
        onclick={oncheckbinaries}
      >
        {binariesLoading ? 'Checking…' : 'Check updates'}
      </button>
    </div>
    </div>
    {#if binariesError}
      <p class="px-4 py-2.5 sm:px-6 text-[13px] text-failed-fg">{binariesError}</p>
    {/if}
    {#if binaries}
      <ScrollList label="External binaries" maxHeight="max-h-[260px]">
        <div data-testid="binary-rows" class="divide-y divide-border/70 md:hidden">
          {#each binaries.binaries as bin (bin.id)}
            <div class="flex flex-col gap-1 px-4 py-3">
              <div class="flex items-center justify-between gap-2">
                <span class="truncate text-[13px] font-medium text-fg-1">{bin.name}</span>
                <span
                  class="inline-flex shrink-0 items-center rounded-full border px-2 py-0.5 text-[12px] font-medium {binaryBadgeClass(
                    bin.state
                  )}"
                >
                  {binaryLabels[bin.state]}
                </span>
              </div>
              <div class="flex min-w-0 items-baseline gap-2 text-[12px] text-fg-3 tabular-nums">
                <span class="whitespace-nowrap">{bin.installedVersion || '—'} → {bin.latestVersion || '—'}</span>
                <span class="ml-auto min-w-0 truncate text-[11px]" title={bin.path}>{bin.path}</span>
              </div>
              {#if bin.error}
                <span class="text-[12px] text-failed-fg">{bin.error}</span>
              {/if}
            </div>
          {/each}
        </div>
      </ScrollList>
      <ScrollList label="External binaries" maxHeight="max-h-[260px]" horizontal>
        <div data-testid="binary-table" class="hidden overflow-x-auto [mask-image:linear-gradient(to_right,#000_0,#000_calc(100%_-_24px),transparent)] md:block md:[mask-image:none]">
          <table class="w-full border-collapse text-left">
            <thead>
              <tr class="border-b border-border bg-surface-0 text-[12px] font-medium text-fg-3">
                <th class="sticky left-0 z-10 whitespace-nowrap border-r border-border bg-surface-0 px-3.5 py-2 lg:static lg:border-r-0">Name</th>
                <th class="px-3 py-2">Installed</th>
                <th class="px-3 py-2">Latest</th>
                <th class="px-3.5 py-2 text-right">State</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-border/70 text-[13px]">
              {#each binaries.binaries as bin (bin.id)}
                <tr class="hover:bg-surface-3/40">
                  <td class="sticky left-0 z-10 border-r border-border bg-surface-2 px-3.5 py-2 lg:static lg:border-r-0">
                    <div class="font-medium text-fg-1">{bin.name}</div>
                    <div class="max-w-[260px] truncate text-[12px] text-fg-3" title={bin.path}>
                      {bin.path}
                    </div>
                  </td>
                  <td class="whitespace-nowrap px-3 py-2 text-fg-2 tabular-nums">{bin.installedVersion || '—'}</td>
                  <td class="whitespace-nowrap px-3 py-2 text-fg-2 tabular-nums">{bin.latestVersion || '—'}</td>
                  <td class="px-3.5 py-2 text-right">
                    <span
                      class="inline-flex items-center rounded-full border px-2 py-0.5 text-[12px] font-medium {binaryBadgeClass(
                        bin.state
                      )}"
                    >
                      {binaryLabels[bin.state]}
                    </span>
                    {#if bin.error}
                      <div class="mt-1 max-w-[220px] whitespace-normal text-[12px] text-failed-fg">
                        {bin.error}
                      </div>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </ScrollList>
    {:else if binariesLoading}
<div class="flex items-center gap-2 px-4 py-4 sm:px-6 text-[13px] text-fg-3" role="status" aria-label="Loading installed versions">
        <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
        <span>Reading installed versions…</span>
      </div>
    {/if}
  </div>
</div>
