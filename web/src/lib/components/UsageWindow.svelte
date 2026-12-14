<script lang="ts">
  import type { UsageView } from '$lib/api/types';

  let { window }: { window: UsageView['windows'][number] } = $props();

  const tone = (percent: number) =>
    percent >= 90 ? 'bg-status-failed' : percent >= 70 ? 'bg-status-needs' : 'bg-status-done';

  function resetLabel(value: string) {
    const date = new Date(/^\d+$/.test(value) ? Number(value) * 1000 : value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }
</script>

<div class="pt-1.5">
  <div class="flex items-baseline justify-between gap-2 text-[11px]">
    <span class="text-fg-2">{window.label}</span>
    <span class="tabular-nums text-fg-3">{Math.round(window.usedPercent)}% used</span>
  </div>
  <div
    class="mt-1 h-1 overflow-hidden rounded-full bg-surface-3"
    role="progressbar"
    aria-label={window.label}
    aria-valuenow={window.usedPercent}
    aria-valuemin="0"
    aria-valuemax="100"
  >
    <div class="h-full rounded-full {tone(window.usedPercent)}" style:width={`${window.usedPercent}%`}></div>
  </div>
  <div class="mt-1 text-[10px] text-fg-4">
    {window.resetsAt ? `Resets ${resetLabel(window.resetsAt)}` : 'No reset time reported'}
  </div>
</div>
