<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import type { BinariesStatus, SystemStatus, TokenStatus } from '$lib/api/types';
  import { rise } from '$lib/motion';
  import { Tabs, TabsIndicator, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import StatusSystem from './StatusSystem.svelte';
  import StatusTokens from './StatusTokens.svelte';

  type StatusTab = 'system' | 'tokens';

  let tab = $state<StatusTab>('system');
  let live = $state(true);

  let systemData = $state<SystemStatus | null>(null);
  let systemLoading = $state(false);
  let systemError = $state('');

  let tokenData = $state<TokenStatus | null>(null);
  let selectedMonth = $state<string | undefined>(undefined);
  let tokenLoading = $state(false);
  let tokenError = $state('');

  let binariesData = $state<BinariesStatus | null>(null);
  let binariesLoading = $state(false);
  let binariesError = $state('');

  async function loadSystem(refresh = false) {
    if (systemLoading && !refresh) return;
    systemLoading = true;
    systemError = '';
    try {
      systemData = await api.systemStatus(refresh);
    } catch (e) {
      systemError = e instanceof Error ? e.message : 'Failed to load system status.';
    } finally {
      systemLoading = false;
    }
  }

  async function loadTokens(month?: string) {
    tokenLoading = true;
    tokenError = '';
    try {
      const next = await api.tokenStatus(month);
      tokenData = next;
      selectedMonth = next.month;
    } catch (e) {
      tokenError = e instanceof Error ? e.message : 'Failed to load token telemetry.';
    } finally {
      tokenLoading = false;
    }
  }

  async function loadBinaries(refresh = false) {
    if (binariesLoading && !refresh) return;
    binariesLoading = true;
    binariesError = '';
    try {
      binariesData = await api.binariesStatus(refresh);
    } catch (e) {
      binariesError = e instanceof Error ? e.message : 'Failed to load external binaries.';
    } finally {
      binariesLoading = false;
    }
  }

  function switchTab(next: StatusTab) {
    tab = next;
    if (next === 'tokens' && !tokenData && !tokenLoading) {
      void loadTokens(selectedMonth);
    }
  }

  onMount(() => {
    void loadSystem(false);
    void loadBinaries(false);
  });

  $effect(() => {
    if (tab !== 'system' || !live) return;
    const timer = setInterval(() => {
      void loadSystem();
    }, 5000);
    return () => clearInterval(timer);
  });
</script>

<Tabs
  value={tab}
  onValueChange={(next) => {
    if (next === 'system' || next === 'tokens') switchTab(next);
  }}
  class="h-full [--brand:var(--accent-global)] [--brand-strong:#7bb7fb] [--brand-fg:#090a0f] [--ring:var(--accent-global)]"
>
  <section class="h-full overflow-y-auto p-4 md:p-6" in:rise|global>
    <div class="mx-auto flex max-w-[1040px] flex-col gap-3">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-border/70 pb-3">
        <TabsList
          aria-label="Status sections"
          class="relative inline-flex rounded-xl border border-border bg-surface-1/85 p-1 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]"
        >
          <TabsIndicator
            class="pointer-events-none absolute top-[var(--active-tab-top)] left-[var(--active-tab-left)] h-[var(--active-tab-height)] w-[var(--active-tab-width)] rounded-lg border border-[var(--accent-global)]/45 bg-[var(--accent-global-soft)] shadow-[0_0_16px_rgb(96_165_250/0.22)] transition-[left,top,width,height] duration-[var(--dur-enter)] ease-[var(--ease-in-out-quint)]"
          />
          <TabsTab
            value="system"
            class="ui-press relative z-10 min-h-11 rounded-lg px-3.5 py-1.5 text-[12px] font-medium text-fg-3 transition-colors hover:text-fg-1 aria-selected:text-fg-1 sm:min-h-8"
          >
            System
          </TabsTab>
          <TabsTab
            value="tokens"
            class="ui-press relative z-10 min-h-11 rounded-lg px-3.5 py-1.5 text-[12px] font-medium text-fg-3 transition-colors hover:text-fg-1 aria-selected:text-fg-1 sm:min-h-8"
          >
            Tokens
          </TabsTab>
        </TabsList>

        <span class="text-[11px] text-fg-3">
          {tab === 'system' ? 'Host, process & storage telemetry' : 'Subscription token & latency ledger'}
        </span>
      </div>

      {#if tab === 'system'}
        {#if systemError}
          <div
            class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-status-failed/40 bg-status-failed/10 px-3 py-2 text-[13px] text-failed-fg shadow-card"
            role="alert"
          >
            <span>{systemError}</span>
            <button
              type="button"
              class="btn ui-press h-7 shrink-0 px-2.5 text-[11px]"
              onclick={() => void loadSystem(true)}
            >
              Retry
            </button>
          </div>
        {/if}
        <StatusSystem
          data={systemData}
          loading={systemLoading}
          {live}
          error={systemError}
          binaries={binariesData}
          {binariesLoading}
          {binariesError}
          ontogglelive={() => (live = !live)}
          onrefresh={() => void loadSystem(true)}
          oncheckbinaries={() => void loadBinaries(true)}
        />
      {:else}
        {#if tokenError}
          <div
            class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-status-failed/40 bg-status-failed/10 px-3 py-2 text-[13px] text-failed-fg shadow-card"
            role="alert"
          >
            <span>{tokenError}</span>
            <button
              type="button"
              class="btn ui-press h-7 shrink-0 px-2.5 text-[11px]"
              onclick={() => void loadTokens(selectedMonth)}
            >
              Retry
            </button>
          </div>
        {/if}
        {#if tokenData}
          <StatusTokens
            data={tokenData}
            loading={tokenLoading}
            onmonthchange={(month) => void loadTokens(month)}
            onrefresh={() => void loadTokens(selectedMonth)}
          />
        {:else if !tokenError}
          <div class="flex flex-col gap-3" role="status" aria-label="Loading token telemetry">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="live-shimmer h-8 w-44 rounded-lg bg-surface-2"></div>
              <div class="flex gap-2">
                <div class="live-shimmer h-8 w-24 rounded-lg bg-surface-2"></div>
                <div class="live-shimmer h-8 w-20 rounded-lg bg-surface-2"></div>
              </div>
            </div>
            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
              {#each [0, 1, 2, 3] as card (card)}
                <div class="rounded-xl border border-border bg-surface-1/85 p-3 shadow-card">
                  <div class="live-shimmer h-3 w-24 rounded bg-surface-2"></div>
                  <div class="skeleton-shimmer mt-3 h-6 w-20 rounded bg-surface-3"></div>
                  <div class="skeleton-shimmer mt-2 h-3 w-16 rounded bg-surface-3"></div>
                </div>
              {/each}
            </div>
            <div class="rounded-xl border border-border bg-surface-1/85 p-3 shadow-card">
              <div class="skeleton-shimmer h-8 rounded-lg bg-surface-3"></div>
            </div>
            <div class="overflow-hidden rounded-xl border border-border bg-surface-1/85 shadow-card">
              <div class="skeleton-shimmer h-8 border-b border-border bg-surface-3"></div>
              {#each [0, 1, 2, 3, 4] as row (row)}
                <div class="flex items-center gap-3 border-b border-border px-3 py-2 last:border-b-0">
                  <div class="live-shimmer h-3 w-40 rounded bg-surface-3"></div>
                  <div class="live-shimmer ml-auto h-3 w-16 rounded bg-surface-3"></div>
                  <div class="live-shimmer h-3 w-12 rounded bg-surface-3"></div>
                </div>
              {/each}
            </div>
            <span class="sr-only">Loading token telemetry…</span>
          </div>
        {/if}
      {/if}
    </div>
  </section>
</Tabs>
