<script lang="ts">
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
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
  const activeIndex = $derived(live ? line.index : -1);
  const activeRun = $derived(activeIndex >= 0 ? runs[activeIndex] : undefined);
  const earlier = $derived(live ? runs.filter((_, index) => index !== activeIndex) : runs);
  const startedAt = $derived(runs.find((run) => run.startedAt)?.startedAt);
  const elapsed = $derived.by(() => {
    const done = runs.reduce((sum, run) => sum + (run.status === 'running' ? 0 : run.elapsedMs || 0), 0);
    const secs = Math.round((startedAt ? Math.max(0, now - startedAt) : done) / 1000);
    return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
  });
  const failed = $derived(line.failed || fold.failed);
  const rowClass =
    'group/row flex min-h-[44px] w-full items-center gap-2 overflow-hidden rounded-xl px-2.5 py-1.5 text-left select-none transition-colors hover:bg-surface-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)] sm:min-h-[32px]';
  const cardClass = $derived(
    `w-full overflow-hidden rounded-2xl border bg-surface-card shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] transition-colors duration-[var(--dur-micro)] ${
      live && !line.failed
        ? 'border-brand/35'
        : failed
          ? 'border-status-failed/35'
          : 'border-white/[0.08] hover:border-white/[0.14]'
    }`
  );

  let panelWrap = $state<HTMLDivElement | null>(null);
  let triggerWrap = $state<HTMLDivElement | null>(null);
  let anchorStop: (() => void) | null = null;

  function releaseCamera() {
    anchorStop?.();
    anchorStop = null;
  }

  $effect(() => () => releaseCamera());

  function toggleWithCamera() {
    if (typeof window === 'undefined' || !triggerWrap || typeof requestAnimationFrame === 'undefined') {
      ontoggle();
      return;
    }
    let parent: HTMLElement | null = triggerWrap.parentElement;
    while (parent) {
      const overflow = getComputedStyle(parent).overflowY;
      if (overflow === 'auto' || overflow === 'scroll') break;
      parent = parent.parentElement;
    }
    if (!parent) {
      ontoggle();
      return;
    }
    releaseCamera();
    const scroller = parent;
    const anchorTop = triggerWrap.getBoundingClientRect().top;
    const until = performance.now() + 380;
    let frame = 0;
    const observer = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(pin) : null;
    function pin() {
      if (!triggerWrap) return;
      const drift = triggerWrap.getBoundingClientRect().top - anchorTop;
      if (Math.abs(drift) > 0.5) scroller.scrollTop += drift;
    }
    function step() {
      pin();
      if (performance.now() < until) {
        frame = requestAnimationFrame(step);
      } else {
        releaseCamera();
      }
    }
    anchorStop = () => {
      cancelAnimationFrame(frame);
      observer?.disconnect();
    };
    if (panelWrap) observer?.observe(panelWrap);
    frame = requestAnimationFrame(step);
    ontoggle();
  }

</script>

<Collapsible
  open={open}
  class={cardClass}
  onOpenChange={(next) => {
    if (next !== open) toggleWithCamera();
  }}
>
  {#if earlier.length > 0}
    <div bind:this={panelWrap}>
      <CollapsiblePanel>
        <ToolFeed runs={earlier} {liveThinking} />
      </CollapsiblePanel>
    </div>
  {/if}

  {#if live && activeRun}
    <div class={earlier.length > 0 && open ? 'border-t border-white/[0.06]' : ''}>
      <ToolFeed runs={[activeRun]} {liveThinking} />
    </div>
  {/if}

  <div bind:this={triggerWrap}>
    <CollapsibleTrigger
      class="{rowClass} {open || (live && activeRun) ? 'border-t border-white/[0.06]' : ''} {open
        ? 'sticky bottom-0 z-10 bg-surface-card'
        : ''}"
      data-testid={live ? 'live-line' : 'work-fold'}
    >
      {#if live}
        <span class="relative flex h-4 w-4 shrink-0 items-center justify-center" aria-hidden="true">
          <span
            class="{MOTION_CLASS.radarRing} absolute inset-0 rounded-full {line.failed ? 'bg-status-failed/25' : 'bg-brand/25'}"
          ></span>
          <span
            class="{MOTION_CLASS.radarCore} relative h-2 w-2 rounded-full {line.failed
              ? 'bg-status-failed shadow-[0_0_8px_var(--status-failed)]'
              : 'bg-brand shadow-[0_0_10px_var(--brand)]'}"
            data-testid="live-core"
          ></span>
        </span>
        <span
          class="min-w-0 flex-1 truncate font-display text-[13px] font-semibold {line.failed
            ? 'text-failed-fg-soft'
            : 'text-fg-1'}"
        >
          {#if !activeRun || activeRun.thinking}
            {#key line.intent}
              <span in:intentSwap class="block truncate">{line.intent}</span>
            {/key}
          {:else}
            Working
          {/if}
        </span>
        {#if earlier.length > 0}
          <span
            class="shrink-0 rounded-md bg-surface-raised px-2 py-0.5 font-mono text-[11px] text-fg-3 tabular-nums"
          >{open ? 'Hide ' : ''}{earlier.length} earlier call{earlier.length === 1 ? '' : 's'}</span
          >
        {/if}
        <span
          class="shrink-0 rounded-md bg-surface-raised px-2 py-0.5 font-mono text-[11px] tabular-nums {line.failed
            ? 'text-failed-fg-soft'
            : 'text-accent-local-fg'}"
        >{elapsed}</span>
        <ChevronUp
          class="h-3.5 w-3.5 shrink-0 text-fg-4 transition-transform duration-[var(--dur-base)] ease-[var(--ease-fluid)] {open
            ? 'rotate-180'
            : ''}"
          aria-hidden="true"
        />
      {:else}
        <span
          class="h-2 w-2 shrink-0 rounded-full {fold.failed
            ? 'bg-status-failed shadow-[0_0_8px_var(--status-failed)]'
            : 'bg-status-done shadow-[0_0_8px_rgba(62,207,142,0.5)]'}"
          aria-hidden="true"
        ></span>
        <span class="flex min-w-0 flex-1 flex-col items-start gap-1 sm:flex-row sm:items-center sm:gap-2">
          {#if line.intent && line.intent !== fold.text}
            <span
              class="w-full min-w-0 truncate font-display text-[13px] font-semibold sm:w-auto sm:flex-1 {failed
                ? 'text-failed-fg-soft'
                : 'text-fg-1'}">{line.intent}</span
            >
          {/if}
          <span
            class="max-w-full shrink-0 truncate rounded-md bg-surface-raised px-2 py-0.5 font-mono text-[10.5px] tabular-nums sm:text-[11px] {failed
              ? 'text-failed-fg-soft'
              : 'text-fg-3'}">{fold.text}</span
          >
        </span>
        <ChevronUp
          class="h-3.5 w-3.5 shrink-0 text-fg-4 transition-transform duration-[var(--dur-base)] ease-[var(--ease-fluid)] {open
            ? 'rotate-180'
            : ''}"
          aria-hidden="true"
        />
      {/if}
    </CollapsibleTrigger>
  </div>
</Collapsible>
