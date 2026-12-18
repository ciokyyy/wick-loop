<script lang="ts">
  import { Meter, MeterIndicator, MeterTrack } from '@ui-sdk/svelte/meter';
  import type { UsageView } from '$lib/api/types';

  let { window }: { window: UsageView['windows'][number] } = $props();

  const toneName = (percent: number) => (percent >= 90 ? 'hot' : percent >= 70 ? 'warn' : 'ok');
  const tone = (percent: number) =>
    percent >= 90 ? 'bg-status-failed' : percent >= 70 ? 'bg-status-needs' : 'bg-status-done';

  function resetLabel(value: string) {
    const date = new Date(/^\d+$/.test(value) ? Number(value) * 1000 : value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }
</script>

<div class="pt-2.5">
  <div class="flex items-baseline justify-between gap-2 text-[13px]">
    <span class="text-fg-2">{window.label}</span>
    <span class="text-[12px] tabular-nums text-fg-3">{Math.round(window.usedPercent)}% used</span>
  </div>
  <Meter
    value={window.usedPercent}
    min={0}
    max={100}
    aria-label={window.label}
    data-tone={toneName(window.usedPercent)}
    class="mt-1 block"
  >
    <MeterTrack class="h-1 overflow-hidden rounded-full bg-surface-3">
      <MeterIndicator class="h-full rounded-full transition-[width] duration-[var(--dur-emphasis)] ease-[var(--ease-out-expo)] {tone(window.usedPercent)}" />
    </MeterTrack>
  </Meter>
  <div class="mt-1.5 text-[12px] text-fg-4">
    {window.resetsAt ? `Resets ${resetLabel(window.resetsAt)}` : 'No reset time reported'}
  </div>
</div>
