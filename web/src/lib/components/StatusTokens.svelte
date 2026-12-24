<script lang="ts">
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Download from '@lucide/svelte/icons/download';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import { Collapsible, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '$lib/toast';
  import Table2 from '@lucide/svelte/icons/table-2';
  import Database from '@lucide/svelte/icons/database';
  import EmptyState from './EmptyState.svelte';
  import {
    createPaginatedRowModel,
    createSortedRowModel,
    createTable,
    createTableState,
    rowPaginationFeature,
    rowSortingFeature,
    sortFns,
    tableFeatures,
    type ColumnDef,
    type PaginationState,
    type SortingState
  } from '@tanstack/svelte-table';
  import type { TokenStatus } from '$lib/api/types';
  import { modelIconId } from '$lib/brands';
  import Brand from './Brand.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import {
    DEFAULT_TOKEN_FILTERS,
    filterTokenRows,
    formatCompactTokens,
    formatLatency,
    formatMonthLabel,
    groupTokenRows,
    rowsToCsv,
    summarizeTokenRows,
    uniqueHarnesses,
    uniqueModels,
    type GroupMode,
    type GroupedTokenRow,
    type TokenFilterState
  } from '$lib/status';

  let {
    data,
    loading = false,
    onmonthchange,
    onrefresh
  }: {
    data: TokenStatus;
    loading?: boolean;
    onmonthchange: (month: string) => void;
    onrefresh: () => void;
  } = $props();

  let filters = $state<TokenFilterState>({ ...DEFAULT_TOKEN_FILTERS });
  let groupMode = $state<GroupMode>('model-harness');
  let filtersOpen = $state(false);
  let expanded = $state('');

  const harnesses = $derived(uniqueHarnesses(data.rows));
  const models = $derived(uniqueModels(data.rows));
  const filteredRows = $derived(filterTokenRows(data.rows, filters));
  const groupedRows = $derived(groupTokenRows(filteredRows, groupMode));
  const totals = $derived(summarizeTokenRows(groupedRows));
  const maxRowTokens = $derived(
    groupedRows.reduce((max, row) => (row.totalTokens > max ? row.totalTokens : max), 0)
  );
  const groupCosts = $derived.by(() => {
    const map = new Map<string, { cost: number; saved: number; hasCost: boolean; hasSaved: boolean }>();
    for (const row of filteredRows) {
      const key =
        groupMode === 'model-harness'
          ? `${row.model}::${row.harness}`
          : groupMode === 'model'
            ? row.model
            : groupMode === 'harness'
              ? row.harness
              : row.projectId;
      const entry = map.get(key) ?? { cost: 0, saved: 0, hasCost: false, hasSaved: false };
      if (typeof row.costUsd === 'number' && Number.isFinite(row.costUsd)) {
        entry.cost += row.costUsd;
        entry.hasCost = true;
      }
      if (typeof row.savedUsd === 'number' && Number.isFinite(row.savedUsd)) {
        entry.saved += row.savedUsd;
        entry.hasSaved = true;
      }
      map.set(key, entry);
    }
    return map;
  });
  const filteredCost = $derived.by(() => {
    let sum = 0;
    let has = false;
    for (const row of filteredRows) {
      if (typeof row.costUsd === 'number' && Number.isFinite(row.costUsd)) {
        sum += row.costUsd;
        has = true;
      }
    }
    return { sum, has };
  });

  const hasActiveFilters = $derived(
    filters.search.trim() !== '' ||
      filters.harness !== 'all' ||
      filters.model !== 'all' ||
      filters.minLatencyMs > 0 ||
      filters.minCalls > 0
  );

  const filterCount = $derived(
    (filters.harness !== 'all' ? 1 : 0) +
      (filters.model !== 'all' ? 1 : 0) +
      (filters.minLatencyMs > 0 ? 1 : 0) +
      (filters.minCalls > 0 ? 1 : 0)
  );

  const panelClass = $derived(
    filtersOpen
      ? 'flex flex-wrap items-center gap-2'
      : 'hidden flex-wrap items-center gap-2 md:flex'
  );

  const emptyLabel = $derived(
    data.rows.length === 0
      ? `No token usage recorded for ${formatMonthLabel(data.month)}.`
      : 'No rows match active filters.'
  );

  const features = tableFeatures({
    rowSortingFeature,
    rowPaginationFeature,
    sortedRowModel: createSortedRowModel(),
    paginatedRowModel: createPaginatedRowModel(),
    sortFns
  });

  const [sorting, setSorting] = createTableState<SortingState>([
    { id: 'totalTokens', desc: true }
  ]);
  const [pagination, setPagination] = createTableState<PaginationState>({
    pageIndex: 0,
    pageSize: 12
  });

  const columns: ColumnDef<typeof features, GroupedTokenRow>[] = [
    { id: 'primary', accessorFn: (r) => r.primary, header: 'Model', sortFn: 'alphanumeric' },
    {
      id: 'harnessLabel',
      accessorFn: (r) => r.harnessLabel,
      header: 'Harness',
      sortFn: 'alphanumeric'
    },
    { id: 'calls', accessorFn: (r) => r.calls, header: 'Calls' },
    { id: 'inputTokens', accessorFn: (r) => r.inputTokens, header: 'Input' },
    { id: 'outputTokens', accessorFn: (r) => r.outputTokens, header: 'Output' },
    { id: 'cachedTokens', accessorFn: (r) => r.cachedTokens, header: 'Cached' },
    { id: 'avgLatencyMs', accessorFn: (r) => r.avgLatencyMs, header: 'Time / call' },
    { id: 'totalTokens', accessorFn: (r) => r.totalTokens, header: 'Total' },
    {
      id: 'costUsd',
      accessorFn: (r) => {
        const entry = groupCosts.get(r.id);
        return entry?.hasCost ? entry.cost : Number.NEGATIVE_INFINITY;
      },
      header: 'Cost'
    }
  ];

  const table = createTable({
    features,
    columns,
    get data() {
      return groupedRows;
    },
    state: {
      get sorting() {
        return sorting();
      },
      get pagination() {
        return pagination();
      }
    },
    onSortingChange: setSorting,
    onPaginationChange: setPagination
  });

  const visibleRows = $derived(table.getRowModel().rows);
  const currentPage = $derived(pagination().pageIndex + 1);
  const pageCount = $derived(Math.max(1, table.getPageCount()));

  function resetPage() {
    setPagination((prev) => (prev.pageIndex === 0 ? prev : { ...prev, pageIndex: 0 }));
  }

  function resetFilters() {
    filters = { ...DEFAULT_TOKEN_FILTERS };
    resetPage();
  }

  function formatUsd(value: number | null | undefined): string {
    return typeof value === 'number' && Number.isFinite(value) ? `$${value.toFixed(2)}` : '—';
  }

  function rowCost(id: string, field: 'cost' | 'saved'): string {
    const entry = groupCosts.get(id);
    if (!entry) return '—';
    if (field === 'cost') return entry.hasCost ? formatUsd(entry.cost) : '—';
    return entry.hasSaved ? formatUsd(entry.saved) : '—';
  }

  function harnessDot(harness: string): string {
    if (harness === 'claude') return 'var(--harness-claude)';
    if (harness === 'pi') return 'var(--harness-pi)';
    if (harness === 'agy') return 'var(--harness-agy)';
    return 'var(--harness-default)';
  }

  function exportCsv() {
    const csv = rowsToCsv(groupedRows);
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `tokens-${data.month}.csv`;
    link.click();
    URL.revokeObjectURL(url);
    toast.success('CSV exported');
  }

  function primaryColumnLabel(mode: GroupMode): string {
    if (mode === 'harness') return 'Harness';
    if (mode === 'project') return 'Project';
    return 'Model';
  }
</script>
<div class="flex flex-col gap-6">
  <div data-testid="token-month-bar" class="flex flex-nowrap items-center justify-between gap-2">
    <div class="inline-flex min-w-0 items-center rounded-lg border border-border/80 bg-surface-1/85 shadow-card">
      <button
        type="button"
        class="ui-press grid h-8 w-8 max-sm:size-11 shrink-0 place-items-center rounded-l-lg text-fg-2 hover:text-fg-1 disabled:opacity-40"
        aria-label="Previous month"
        disabled={loading || !data.prevMonth}
        onclick={() => {
          if (data.prevMonth) {
            resetPage();
            onmonthchange(data.prevMonth);
          }
        }}
      >
        <ChevronLeft size={15} aria-hidden="true" />
      </button>
      {#if data.availableMonths.length > 1}
        <select
          aria-label="Month"
          class="h-8 min-w-0 max-w-[140px] bg-transparent px-1 text-[13px] font-medium text-fg-1 focus:outline-none"
          value={data.month}
          disabled={loading}
          onchange={(e) => {
            resetPage();
            onmonthchange(e.currentTarget.value);
          }}
        >
          {#each data.availableMonths as month (month)}
            <option value={month} class="bg-surface-2 text-fg-1">{formatMonthLabel(month)}</option>
          {/each}
        </select>
      {:else}
        <span class="truncate px-2 text-[13px] font-medium text-fg-1">{formatMonthLabel(data.month)}</span>
      {/if}
      <button
        type="button"
        class="ui-press grid h-8 w-8 max-sm:size-11 shrink-0 place-items-center rounded-r-lg text-fg-2 hover:text-fg-1 disabled:opacity-40"
        aria-label="Next month"
        disabled={loading || !data.nextMonth}
        onclick={() => {
          if (data.nextMonth) {
            resetPage();
            onmonthchange(data.nextMonth);
          }
        }}
      >
        <ChevronRight size={15} aria-hidden="true" />
      </button>
    </div>

    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        class="btn ui-press grid size-9 max-sm:size-11 shrink-0 place-items-center px-0 md:h-8 md:w-auto md:px-3"
        aria-label="Export CSV"
        title="Export CSV"
        disabled={groupedRows.length === 0}
        onclick={exportCsv}
      >
        <Download size={14} aria-hidden="true" class="md:hidden" />
        <span class="hidden text-[13px] md:inline">Export CSV</span>
      </button>
      <button
        type="button"
        class="btn ui-press grid size-9 max-sm:size-11 shrink-0 place-items-center px-0 md:h-8 md:w-auto md:px-3"
        aria-label="Refresh"
        title="Refresh"
        disabled={loading}
        onclick={onrefresh}
      >
        <RefreshCw size={14} aria-hidden="true" class="md:hidden" />
        <span class="hidden text-[13px] md:inline">{loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </div>

  <div class="grid grid-cols-2 gap-3 lg:grid-cols-3 xl:grid-cols-5">
    <div class="rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:p-4">
      <div class="text-[12px] font-medium text-fg-3">Total tokens</div>
      <div class="mt-1 text-[16px] font-semibold tracking-tight text-fg-1 tabular-nums md:text-[18px]">
        {formatCompactTokens(data.summary.totalTokens)}
      </div>
      <div class="mt-0.5 text-[12px] text-fg-3 tabular-nums">
        {data.summary.totalCalls.toLocaleString('en-US')} calls
      </div>
    </div>

    <div class="rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:p-4">
      <div class="text-[12px] font-medium text-fg-3">Cache hit</div>
      <div class="mt-1 text-[16px] font-semibold tracking-tight text-status-done tabular-nums md:text-[18px]">
        {data.summary.cacheHitPercent.toFixed(1)}%
      </div>
      <div class="mt-0.5 text-[12px] text-fg-3 tabular-nums">
        {formatCompactTokens(data.summary.cachedTokens)} cached read
      </div>
    </div>

    <div class="rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:p-4">
      <div class="text-[12px] font-medium text-fg-3">Avg latency</div>
      <div class="mt-1 whitespace-nowrap text-[16px] font-semibold tracking-tight text-status-working tabular-nums md:text-[18px]">
        {formatLatency(data.summary.avgLatencyMs)}
      </div>
      <div class="mt-0.5 whitespace-nowrap text-[12px] text-fg-3 tabular-nums">
        p95 {formatLatency(data.summary.p95LatencyMs)}
      </div>
    </div>

    <div class="rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:p-4">
      <div class="text-[12px] font-medium text-fg-3">Top token sink</div>
      <div
        class="mt-1 truncate text-[16px] font-semibold tracking-tight text-fg-1"
        title={data.summary.topSinkName || 'No token sink yet'}
      >
        {data.summary.topSinkName || '–'}
      </div>
      <div class="mt-0.5 text-[12px] text-fg-3 tabular-nums">
        {#if data.summary.topSinkTokens > 0}
          {formatCompactTokens(data.summary.topSinkTokens)} ({data.summary.topSinkSharePercent.toFixed(0)}%)
        {:else}
          No activity yet
        {/if}
      </div>
    </div>

    <div class="rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:p-4">
      <div class="text-[12px] font-medium text-fg-3">Cost</div>
      <div class="mt-1 text-[16px] font-semibold tracking-tight text-fg-1 tabular-nums md:text-[18px]">
        {formatUsd(data.summary.costUsd)}
      </div>
      <div class="mt-0.5 text-[12px] text-fg-3 tabular-nums">
        saved {formatUsd(data.summary.savedUsd)}
      </div>
    </div>
  </div>

  <div class="flex flex-col gap-4 sm:p-6 rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
    <div class="flex flex-wrap items-center gap-2">
      <Input
        type="search"
        aria-label="Filter telemetry"
        placeholder="Filter model, harness, project…"
        class="h-11 min-w-0 flex-1 rounded-lg border border-border bg-surface-1 px-2.5 text-[13px] text-fg-1 placeholder:text-fg-3 focus:border-fg-3 focus:outline-none md:h-8"
        value={filters.search}
        onValueChange={(value) => {
          filters.search = value;
          resetPage();
        }}
      />

      <Collapsible bind:open={filtersOpen} class="contents">
        <CollapsibleTrigger
          class="ui-press inline-flex min-h-11 shrink-0 items-center gap-1.5 rounded-lg border border-border bg-surface-1 px-3 text-[13px] font-medium text-fg-2 md:hidden"
          aria-controls="token-filters"
        >
          <SlidersHorizontal size={13} aria-hidden="true" />
          Filters{filterCount > 0 ? ` (${filterCount})` : ''}
          <ChevronDown
            size={13}
            aria-hidden="true"
            class="transition-transform {filtersOpen ? 'rotate-180' : ''}"
          />
        </CollapsibleTrigger>
        <div id="token-filters" class={panelClass}>
        <select
          aria-label="Harness filter"
          class="h-8 rounded-lg border border-border bg-surface-1 px-2 text-[13px] text-fg-2 focus:outline-none"
          value={filters.harness}
          onchange={(e) => {
            filters.harness = e.currentTarget.value;
            resetPage();
          }}
        >
          <option value="all">All harnesses</option>
          {#each harnesses as h (h.value)}
            <option value={h.value}>{h.label}</option>
          {/each}
        </select>

        <select
          aria-label="Model filter"
          class="h-8 max-w-[200px] rounded-lg border border-border bg-surface-1 px-2 text-[13px] text-fg-2 focus:outline-none"
          value={filters.model}
          onchange={(e) => {
            filters.model = e.currentTarget.value;
            resetPage();
          }}
        >
          <option value="all">All models</option>
          {#each models as model (model)}
            <option value={model}>{model}</option>
          {/each}
        </select>

        <select
          aria-label="Minimum latency"
          class="h-8 rounded-lg border border-border bg-surface-1 px-2 text-[13px] text-fg-2 focus:outline-none"
          value={String(filters.minLatencyMs)}
          onchange={(e) => {
            filters.minLatencyMs = Number(e.currentTarget.value);
            resetPage();
          }}
        >
          <option value="0">Any latency</option>
          <option value="1000">Latency ≥ 1s</option>
          <option value="3000">Latency ≥ 3s</option>
          <option value="8000">Latency ≥ 8s</option>
        </select>

        <select
          aria-label="Minimum calls"
          class="h-8 rounded-lg border border-border bg-surface-1 px-2 text-[13px] text-fg-2 focus:outline-none"
          value={String(filters.minCalls)}
          onchange={(e) => {
            filters.minCalls = Number(e.currentTarget.value);
            resetPage();
          }}
        >
          <option value="0">Any calls</option>
          <option value="10">Calls ≥ 10</option>
          <option value="50">Calls ≥ 50</option>
          <option value="100">Calls ≥ 100</option>
        </select>

        <select
          aria-label="Group by"
          class="h-8 rounded-lg border border-border bg-surface-1 px-2 text-[13px] text-fg-1 focus:outline-none"
          value={groupMode}
          onchange={(e) => {
            groupMode = e.currentTarget.value as GroupMode;
            resetPage();
          }}
        >
          <option value="model-harness">Group: Model + Harness</option>
          <option value="model">Group: Model</option>
          <option value="harness">Group: Harness</option>
          <option value="project">Group: Project</option>
        </select>
        </div>
      </Collapsible>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex flex-wrap items-center gap-1.5">
        {#if filters.search.trim()}
          <button
            type="button"
            class="inline-flex items-center gap-1 max-sm:min-h-11 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2 hover:text-fg-1"
            onclick={() => {
              filters.search = '';
              resetPage();
            }}
          >
            search: {filters.search.trim()} ×
          </button>
        {/if}
        {#if filters.harness !== 'all'}
          <button
            type="button"
            class="inline-flex items-center gap-1 max-sm:min-h-11 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2 hover:text-fg-1"
            onclick={() => {
              filters.harness = 'all';
              resetPage();
            }}
          >
            harness: {filters.harness} ×
          </button>
        {/if}
        {#if filters.model !== 'all'}
          <button
            type="button"
            class="inline-flex items-center gap-1 max-sm:min-h-11 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2 hover:text-fg-1"
            onclick={() => {
              filters.model = 'all';
              resetPage();
            }}
          >
            model: {filters.model} ×
          </button>
        {/if}
        {#if filters.minLatencyMs > 0}
          <button
            type="button"
            class="inline-flex items-center gap-1 max-sm:min-h-11 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2 hover:text-fg-1"
            onclick={() => {
              filters.minLatencyMs = 0;
              resetPage();
            }}
          >
            latency ≥ {formatLatency(filters.minLatencyMs)} ×
          </button>
        {/if}
        {#if filters.minCalls > 0}
          <button
            type="button"
            class="inline-flex items-center gap-1 max-sm:min-h-11 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2 hover:text-fg-1"
            onclick={() => {
              filters.minCalls = 0;
              resetPage();
            }}
          >
            calls ≥ {filters.minCalls} ×
          </button>
        {/if}
        {#if hasActiveFilters}
          <button
            type="button"
            class="inline-flex items-center max-sm:min-h-11 text-[12px] text-fg-3 underline hover:text-fg-1"
            onclick={resetFilters}
          >
            Reset
          </button>
        {/if}
      </div>
      <span class="text-[12px] text-fg-3 tabular-nums">
        Showing {groupedRows.length} {groupedRows.length === 1 ? 'group' : 'groups'} · {filteredRows.length} rows
      </span>
    </div>
  </div>

  <div data-testid="token-cards" class="flex flex-col gap-2 md:hidden">
    {#if visibleRows.length === 0}
<EmptyState icon={Table2} title={emptyLabel} description="Change the month or clear filters to see token telemetry." />
    {:else}
      <ScrollList label="Token telemetry" maxHeight="max-h-[340px]" horizontal>
        <div class="flex flex-col gap-2">
          {#each visibleRows as row (row.original.id)}
            {@const item = row.original}
            <div class="overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
              <button
                type="button"
                class="ui-press flex w-full max-sm:min-h-11 items-center gap-2.5 px-3 py-2.5 text-left"
                aria-expanded={expanded === item.id}
                onclick={() => (expanded = expanded === item.id ? '' : item.id)}
              >
                <Brand
                  id={modelIconId({ provider: item.iconProvider, source: item.iconSource })}
                  size={18}
                />
                <span class="min-w-0 flex-1">
                  <span class="block truncate text-[13px] font-medium text-fg-1">{item.primary}</span>
                  <span class="block truncate text-[12px] text-fg-3">{item.secondary}</span>
                </span>
                <span
                  class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2"
                >
                  <span class="h-1.5 w-1.5 rounded-full" style:background={harnessDot(item.harness)}></span>
                  {item.harnessLabel}
                </span>
                <ChevronDown
                  size={14}
                  aria-hidden="true"
                  class="shrink-0 text-fg-3 transition-transform {expanded === item.id
                    ? 'rotate-180'
                    : ''}"
                />
              </button>
              <div class="grid grid-cols-3 gap-2 border-t border-border/70 px-3 py-2">
                <div>
                  <div class="text-[11px] text-fg-3">Tokens</div>
                  <div class="text-[13px] font-medium text-fg-1 tabular-nums">
                    {formatCompactTokens(item.totalTokens)}
                  </div>
                </div>
                <div>
                  <div class="text-[11px] text-fg-3">Cache</div>
                  <div class="text-[13px] font-medium text-status-done tabular-nums">
                    {item.cacheHitPercent.toFixed(0)}%
                  </div>
                </div>
                <div>
                  <div class="text-[11px] text-fg-3">Avg / p95</div>
                  <div class="text-[13px] font-medium text-fg-1 tabular-nums">
                    {formatLatency(item.avgLatencyMs)} · {formatLatency(item.p95LatencyMs)}
                  </div>
                  <div class="text-[11px] text-fg-3 tabular-nums">{item.calls} calls</div>
                </div>
              </div>
              <div class="grid grid-cols-2 gap-2 border-t border-border/70 px-3 py-2">
                <div>
                  <div class="text-[11px] text-fg-3">Cost</div>
                  <div class="text-[13px] font-medium text-fg-1 tabular-nums">
                    {rowCost(item.id, 'cost')}
                  </div>
                </div>
                <div>
                  <div class="text-[11px] text-fg-3">Saved</div>
                  <div class="text-[13px] font-medium text-status-done tabular-nums">
                    {rowCost(item.id, 'saved')}
                  </div>
                </div>
              </div>
              {#if expanded === item.id}
                <div class="grid grid-cols-2 gap-2 border-t border-border/70 bg-surface-0/70 px-3 py-2">
                  <div>
                    <div class="text-[11px] text-fg-3">Project</div>
                    <div class="truncate text-[13px] text-fg-2">{item.projectLabel}</div>
                  </div>
                  <div>
                    <div class="text-[11px] text-fg-3">Input</div>
                    <div class="text-[13px] text-fg-2 tabular-nums">
                      {formatCompactTokens(item.inputTokens)}
                    </div>
                  </div>
                  <div>
                    <div class="text-[11px] text-fg-3">Output</div>
                    <div class="text-[13px] text-fg-2 tabular-nums">
                      {formatCompactTokens(item.outputTokens)}
                    </div>
                  </div>
                  <div>
                    <div class="text-[11px] text-fg-3">Cached</div>
                    <div class="text-[13px] text-fg-2 tabular-nums">
                      {formatCompactTokens(item.cachedTokens)}
                    </div>
                  </div>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      </ScrollList>
    {/if}
  </div>

  {#if pageCount > 1}
    <div
      class="flex items-center justify-between rounded-2xl border border-border/80 bg-surface-1/85 px-4 py-2.5 text-[12px] text-fg-3 shadow-card md:hidden"
    >
      <span class="tabular-nums">Page {currentPage} of {pageCount}</span>
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          class="btn min-h-9 px-2.5 text-[12px]"
          disabled={!table.getCanPreviousPage()}
          onclick={() => table.previousPage()}
        >
          Prev
        </button>
        <button
          type="button"
          class="btn min-h-9 px-2.5 text-[12px]"
          disabled={!table.getCanNextPage()}
          onclick={() => table.nextPage()}
        >
          Next
        </button>
      </div>
    </div>
  {/if}


  <div data-testid="token-table" class="hidden overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] md:block">
    <ScrollList label="Token telemetry" maxHeight="max-h-[340px]" horizontal>
      <table class="w-full border-collapse text-left">
        <thead>
          {#each table.getHeaderGroups() as headerGroup (headerGroup.id)}
            <tr class="border-b border-border bg-surface-0/95 text-[12px] font-medium text-fg-3">
              {#each headerGroup.headers as header, idx (header.id)}
                {@const sorted = header.column.getIsSorted()}
                {@const alignRight = idx >= 2}
                <th class="whitespace-nowrap px-3 py-2 {idx === 0 ? 'sticky left-0 z-10 border-r border-border bg-surface-0 pl-3.5 lg:static lg:border-r-0' : ''} {idx === 8 ? 'pr-3.5' : ''} {alignRight ? 'text-right' : ''}">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 max-sm:min-h-11 hover:text-fg-1 {alignRight ? 'justify-end' : ''}"
                    onclick={header.column.getToggleSortingHandler()}
                  >
                    <span>
                      {header.id === 'primary'
                        ? primaryColumnLabel(groupMode)
                        : String(header.column.columnDef.header ?? '')}
                    </span>
                    {#if sorted === 'asc'}
                      <ArrowUp size={12} aria-hidden="true" />
                    {:else if sorted === 'desc'}
                      <ArrowDown size={12} aria-hidden="true" />
                    {/if}
                  </button>
                </th>
              {/each}
            </tr>
          {/each}
        </thead>

        <tbody class="divide-y divide-border/70 text-[13px]">
          {#if visibleRows.length === 0}
            <tr>
<td colspan="9" class="px-4 py-6">
                <EmptyState icon={Table2} title={emptyLabel} description="Change the month or clear filters to see token telemetry." />
              </td>
            </tr>
          {:else}
            {#each visibleRows as row (row.original.id)}
              {@const item = row.original}
              {@const sharePct = maxRowTokens > 0 ? (item.totalTokens / maxRowTokens) * 100 : 0}
              <tr class="hover:bg-surface-3/40">
                <td class="sticky left-0 z-10 border-r border-border bg-surface-2 py-2 pl-3.5 pr-3 lg:static lg:border-r-0">
                  <div class="flex items-center gap-2">
                    <Brand
                      id={modelIconId({ provider: item.iconProvider, source: item.iconSource })}
                      size={16}
                    />
                    <div class="min-w-0">
                      <div class="truncate font-medium text-fg-1">{item.primary}</div>
                      <div class="truncate text-[12px] text-fg-3">{item.secondary}</div>
                    </div>
                  </div>
                </td>
                <td class="px-3 py-2">
                  <span class="inline-flex items-center gap-1.5 rounded-full border border-border bg-surface-3 px-2 py-0.5 text-[12px] text-fg-2">
                    <span
                      class="h-1.5 w-1.5 rounded-full"
                      style:background={harnessDot(item.harness)}
                    ></span>
                    {item.harnessLabel}
                  </span>
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-right text-fg-2 tabular-nums">
                  {item.calls.toLocaleString('en-US')}
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-right text-fg-2 tabular-nums">
                  {formatCompactTokens(item.inputTokens)}
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-right text-fg-2 tabular-nums">
                  {formatCompactTokens(item.outputTokens)}
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-right tabular-nums">
                  <span class="text-fg-2">{formatCompactTokens(item.cachedTokens)}</span>
                  <span class="ml-1 text-[12px] text-status-done">{item.cacheHitPercent.toFixed(0)}%</span>
                </td>
                <td class="whitespace-nowrap px-3 py-2 text-right tabular-nums">
                  <div class="text-fg-1">{formatLatency(item.avgLatencyMs)}</div>
                  <div class="text-[11px] text-fg-3">p95 {formatLatency(item.p95LatencyMs)}</div>
                </td>
                <td class="whitespace-nowrap py-2 pl-3 pr-3 text-right tabular-nums">
                  <div class="font-medium text-fg-1">{formatCompactTokens(item.totalTokens)}</div>
                  <div class="ml-auto mt-1 h-1 w-16 overflow-hidden rounded-full bg-surface-3">
                    <div
                      class="h-full rounded-full bg-status-working"
                      style:width="{Math.max(4, Math.min(100, sharePct))}%"
                    ></div>
                  </div>
                </td>
                <td class="whitespace-nowrap py-2 pl-3 pr-3.5 text-right tabular-nums">
                  <div class="font-medium text-fg-1">{rowCost(item.id, 'cost')}</div>
                  <div class="text-[11px] text-fg-3">saved {rowCost(item.id, 'saved')}</div>
                </td>
              </tr>
            {/each}
          {/if}
        </tbody>

        {#if groupedRows.length > 0}
          <tfoot>
            <tr class="border-t border-border bg-surface-0 text-[13px] font-medium text-fg-1 tabular-nums">
              <td class="py-2 pl-3.5 pr-3" colspan="2">
                Filtered total ({groupedRows.length} {groupedRows.length === 1 ? 'group' : 'groups'})
              </td>
              <td class="px-3 py-2 text-right">{totals.calls.toLocaleString('en-US')}</td>
              <td class="px-3 py-2 text-right">{formatCompactTokens(totals.inputTokens)}</td>
              <td class="px-3 py-2 text-right">{formatCompactTokens(totals.outputTokens)}</td>
              <td class="px-3 py-2 text-right">
                {formatCompactTokens(totals.cachedTokens)}
                <span class="ml-1 text-[12px] text-status-done">{totals.cacheHitPercent.toFixed(0)}%</span>
              </td>
              <td class="whitespace-nowrap px-3 py-2 text-right">{formatLatency(totals.avgLatencyMs)}</td>
              <td class="py-2 pl-3 pr-3.5 text-right">{formatCompactTokens(totals.totalTokens)}</td>
              <td class="whitespace-nowrap py-2 pl-3 pr-3.5 text-right">{filteredCost.has ? formatUsd(filteredCost.sum) : '—'}</td>
            </tr>
          </tfoot>
        {/if}
      </table>
    </ScrollList>

    {#if pageCount > 1}
      <div class="flex items-center justify-between border-t border-border px-4 py-3 sm:px-6 text-[12px] text-fg-3">
        <span class="tabular-nums">Page {currentPage} of {pageCount}</span>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            class="btn h-7 px-2.5 text-[12px]"
            disabled={!table.getCanPreviousPage()}
            onclick={() => table.previousPage()}
          >
            Prev
          </button>
          <button
            type="button"
            class="btn h-7 px-2.5 text-[12px]"
            disabled={!table.getCanNextPage()}
            onclick={() => table.nextPage()}
          >
            Next
          </button>
        </div>
      </div>
    {/if}
  </div>

  <div class="flex flex-col gap-4 rounded-2xl border border-border/80 bg-surface-1/85 p-4 sm:p-6 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
    <div class="flex items-center justify-between">
      <h2 class="text-[14px] font-semibold text-fg-1">What uses the most tokens</h2>
      <span class="text-[12px] text-fg-3 tabular-nums">{data.sinks.length} sinks</span>
    </div>
    {#if data.sinks.length === 0}
<EmptyState icon={Database} title={`No token sinks recorded for ${formatMonthLabel(data.month)}.`} description="Token sinks appear once requests are recorded." />
    {:else}
      <ScrollList label="Telemetry sinks" maxHeight="max-h-[220px]">
        <div class="flex flex-col gap-2">
          {#each data.sinks as sink (`${sink.category}:${sink.name}`)}
          <div class="flex items-center gap-3 text-[13px]">
            <div class="flex min-w-0 flex-1 items-center gap-2">
              <span class="truncate font-medium text-fg-1">{sink.name}</span>
              <span class="shrink-0 rounded-full border border-border bg-surface-3 px-1.5 py-0.5 text-[11px] text-fg-3">
                {sink.category}
              </span>
            </div>
            <span class="shrink-0 text-[12px] text-fg-3 tabular-nums">
              {sink.calls.toLocaleString('en-US')} {sink.calls === 1 ? 'call' : 'calls'}
            </span>
            <div class="hidden h-1.5 w-28 overflow-hidden rounded-full bg-surface-3 sm:block">
              <div
                    class="h-full rounded-full bg-status-needs transition-[width] duration-[var(--dur-base)]"
                style:width="{Math.max(2, Math.min(100, sink.sharePercent))}%"
              ></div>
            </div>
            <span class="w-16 shrink-0 text-right font-medium text-fg-1 tabular-nums">
              {formatCompactTokens(sink.tokens)}
            </span>
            <span class="w-10 shrink-0 text-right text-[12px] text-fg-3 tabular-nums">
              {sink.sharePercent.toFixed(0)}%
            </span>
          </div>
        {/each}
        </div>
      </ScrollList>
    {/if}
  </div>
</div>
