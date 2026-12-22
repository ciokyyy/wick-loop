<script lang="ts">
  import * as Popover from '$lib/components/ui/popover';
  import { Meter, MeterIndicator, MeterTrack } from '@ui-sdk/svelte/meter';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { api } from '$lib/api';
  import type { UsageView } from '$lib/api/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
  let { provider, working = false }: { provider: string | null; working?: boolean } = $props();

  let windows = $state<UsageView['windows']>([]);
  let now = $state(Date.now());

  const shown = $derived(
    windows.find((entry) => entry.label.endsWith('5-hour')) ?? windows[0]
  );
  const toneName = (percent: number) => (percent >= 90 ? 'hot' : percent >= 70 ? 'warn' : 'ok');
  const tone = (percent: number) =>
    percent >= 90 ? 'bg-status-failed' : percent >= 70 ? 'bg-status-needs' : 'bg-status-done';

  function resets(value: string | null | undefined) {
    const at = new Date(value && /^\d+$/.test(value) ? Number(value) * 1000 : (value ?? NaN));
    const minutes = Math.round((at.getTime() - now) / 60000);
    if (Number.isNaN(minutes) || minutes <= 0) return 'resetting';
    return minutes < 60 ? `in ${minutes}m` : `in ${Math.floor(minutes / 60)}h ${minutes % 60}m`;
  }

  $effect(() => {
    const id = provider;
    if (!id || working || !pluginStore.loaded || !pluginStore.isEnabled('plugin.usage')) {
      windows = [];
      return;
    }
    let stale = false;
    api.providerUsage(id).then(
      (view) => { if (!stale) windows = view.windows; },
      () => { if (!stale) windows = []; }
    );
    return () => { stale = true; };
  });

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(timer);
  });
</script>

{#if provider && pluginStore.loaded && pluginStore.isEnabled('plugin.usage') && shown}
  <Popover.Root>
    <Popover.Trigger
      class="group flex h-8 w-full shrink-0 items-center gap-2 rounded-full border border-white/[0.08] bg-surface-input px-2.5 text-[11px] text-fg-3 transition-colors hover:border-white/[0.14] hover:bg-surface-raised hover:text-fg-2"
      aria-label="Quota windows"
    >
      <span class="shrink-0 font-medium text-fg-2">{shown.label}</span>
      <span class="h-1 w-12 shrink-0 overflow-hidden rounded-full bg-surface-pill-strong">
        <span
          class="block h-full rounded-full {tone(shown.usedPercent)}"
          style:width={`${Math.min(100, shown.usedPercent)}%`}
        ></span>
      </span>
      <span class="shrink-0 font-mono text-[11px] tabular-nums text-fg-2">{Math.round(shown.usedPercent)}%</span>
      <span class="hidden truncate text-fg-4 tabular-nums xl:inline">resets {resets(shown.resetsAt)}</span>
      <ChevronDown class="size-3.5 shrink-0 text-fg-4 transition-transform group-aria-expanded:rotate-180" />
    </Popover.Trigger>
    <Popover.Content
      side="bottom"
      align="end"
      alignOffset={12}
      sideOffset={6}
      class="w-[310px] gap-0 overflow-hidden rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-0 shadow-[0_24px_60px_-20px_rgba(0,0,0,0.85)] backdrop-blur-xl"
    >
      <div class="flex items-center justify-between border-b border-white/[0.07] px-4 py-3">
        <p class="text-[12px] font-semibold text-fg-1">Live Quota Windows</p>
        <span class="font-mono text-[10px] text-fg-4">this session</span>
      </div>
      <div class="grid gap-3.5 p-4">
        {#each windows as window (window.label)}
          {@const percent = Math.min(100, Math.max(0, window.usedPercent))}
          <div>
            <div class="flex items-baseline justify-between gap-2 text-[11.5px]">
              <span class="text-fg-2">{window.label}</span>
              <span class="font-mono text-[11px] tabular-nums text-fg-3">{Math.round(window.usedPercent)}% used</span>
            </div>
            <Meter
              value={window.usedPercent}
              min={0}
              max={100}
              aria-label={window.label}
              data-tone={toneName(window.usedPercent)}
              class="mt-1.5 block"
            >
              <MeterTrack class="h-1 overflow-hidden rounded-full bg-surface-pill-strong">
                <MeterIndicator class="h-full rounded-full {tone(window.usedPercent)}" />
              </MeterTrack>
            </Meter>
            <p class="mt-1 font-mono text-[10px] text-fg-4 tabular-nums">Resets {resets(window.resetsAt)}</p>
          </div>
        {/each}
      </div>
    </Popover.Content>
  </Popover.Root>
{/if}
