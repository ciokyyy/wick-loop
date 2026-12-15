<script lang="ts">
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import { intentSwap, MOTION_CLASS } from '$lib/motion';
  import { foldLabel, liveLine } from '$lib/workFold';
  import type { ToolRun } from '$lib/toolRuns';
  import ToolFeed from './ToolFeed.svelte';

  let {
    runs,
    live,
    open,
    ontoggle,
    liveThinking = true
  }: { runs: ToolRun[]; live: boolean; open: boolean; ontoggle: () => void; liveThinking?: boolean } = $props();

  let now = $state(Date.now());
  $effect(() => {
    if (!live) return;
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const line = $derived(liveLine(runs));
  const fold = $derived(foldLabel(runs));
  const activeRun = $derived(live ? runs[line.index] : undefined);
  const startedAt = $derived(runs.find((run) => run.startedAt)?.startedAt);
  const elapsed = $derived.by(() => {
    const done = runs.reduce((sum, run) => sum + (run.status === 'running' ? 0 : run.elapsedMs || 0), 0);
    const secs = Math.round((startedAt ? Math.max(0, now - startedAt) : done) / 1000);
    return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
  });
  const summary = $derived.by(() => {
    const done = runs.reduce((sum, run) => sum + (run.status === 'running' ? 0 : run.elapsedMs || 0), 0);
    return `Worked for ${(done / 1000).toFixed(1)}s · ${runs.length} tool${runs.length === 1 ? '' : 's'}`;
  });
  const rowClass =
    'group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-lg px-2 text-left select-none hover:bg-surface-2 focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[28px]';
  const dotTone = $derived(line.failed ? 'bg-status-failed' : 'running-dot bg-status-working');
  const liveTone = $derived(line.failed ? 'text-status-failed' : 'text-status-working');
</script>

<Collapsible
  open={open}
  onOpenChange={(next) => {
    if (next !== open) ontoggle();
  }}
>
  <CollapsibleTrigger
    class="{rowClass} {open ? 'sticky top-0 z-10 bg-background' : ''}"
    data-testid={live ? 'live-line' : 'work-fold'}
  >
    {#if live}
      <span class="relative flex h-3 w-3 shrink-0 items-center justify-center" aria-hidden="true">
        <span
          class="{MOTION_CLASS.radarRing} absolute inset-0 rounded-full {line.failed ? 'bg-status-failed/40' : 'bg-status-working/40'}"
        ></span>
        <span
          class="{MOTION_CLASS.radarCore} relative h-[5px] w-[5px] rounded-full {dotTone}"
          data-testid="live-core"
        ></span>
      </span>
      <span class="min-w-0 flex-1">
        {#key line.intent}
          <span
            in:intentSwap
            class="block whitespace-pre-line text-[13px] [overflow-wrap:anywhere] {line.failed ? 'text-status-failed' : 'live-shimmer'}"
          >{line.intent}</span>
        {/key}
        {#if line.call}<span class="line-clamp-3 block whitespace-pre-wrap font-mono text-[12px] text-fg-4 [overflow-wrap:anywhere]">{line.call}</span>{/if}
      </span>
      <span class="shrink-0 text-xs tabular-nums {liveTone}">{elapsed}</span>
    {:else}
      <span class="h-px w-6 shrink-0 bg-border" aria-hidden="true"></span>
      <span class="min-w-0 truncate text-xs {fold.failed ? 'text-status-failed' : 'text-fg-3'}">{fold.text}</span>
      <span class="hidden shrink-0 text-[11px] text-fg-4 tabular-nums sm:inline">{summary}</span>
      <span class="shrink-0 text-[13px] leading-none text-fg-4 transition-transform duration-100 {open ? 'rotate-90' : ''}" aria-hidden="true">›</span>
      <span class="h-px min-w-0 flex-1 bg-border" aria-hidden="true"></span>
    {/if}
  </CollapsibleTrigger>
  <CollapsiblePanel>
    <div class="wave relative min-w-0 border-l border-border pl-1.5">
      <ToolFeed {runs} {liveThinking} omitRun={activeRun} />
    </div>
  </CollapsiblePanel>
</Collapsible>
