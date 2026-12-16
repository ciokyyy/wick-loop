<script lang="ts">
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import { intentSwap, MOTION_CLASS } from '$lib/motion';
  import { foldLabel, liveLine } from '$lib/workFold';
  import { bareName, family } from '$lib/toolfeed';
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
    'group/row flex min-h-[44px] w-full items-center gap-2.5 overflow-hidden rounded-xl px-2 py-1.5 text-left select-none transition-colors hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px]';
  const cardClass = $derived(
    `w-full rounded-2xl border bg-[#11141D] p-3 shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] transition-colors duration-200 ${
      live && !line.failed
        ? 'border-[#FF7A3D]/35'
        : failed
          ? 'border-[#F87171]/35'
          : 'border-white/[0.08] hover:border-white/[0.14]'
    }`
  );
  const VERBS: Record<string, [string, string]> = {
    execute: ['EXEC', 'bg-[#1B2030] text-[#C6CCE0]'],
    read: ['READ', 'bg-[#60A5FA]/12 text-[#7BB8FF]'],
    bash: ['BASH', 'bg-[#3ECF8E]/12 text-[#5CE0A4]'],
    background: ['BASH', 'bg-[#3ECF8E]/12 text-[#5CE0A4]'],
    edit: ['EDIT', 'bg-[#FBBF24]/15 text-[#FCD34D]'],
    write: ['EDIT', 'bg-[#FBBF24]/15 text-[#FCD34D]'],
    grep: ['GREP', 'bg-[#C792EA]/14 text-[#D8B4FE]'],
    find: ['GREP', 'bg-[#C792EA]/14 text-[#D8B4FE]'],
    websearch: ['WEB', 'bg-[#56D4DD]/14 text-[#67E8F9]'],
    fetch: ['WEB', 'bg-[#56D4DD]/14 text-[#67E8F9]'],
    compress: ['FOLD', 'bg-[#9D8CFF]/15 text-[#C4B5FD]'],
    decompress: ['RESTORE', 'bg-[#9D8CFF]/15 text-[#C4B5FD]'],
    submit: ['AGENT', 'bg-[#B392F0]/14 text-[#C4B5FD]']
  };
  const preview = $derived.by(() => {
    const run = [...runs].reverse().find((item) => !item.thinking);
    if (!run) return { label: 'THINK', tone: 'bg-[#B392F0]/14 text-[#C4B5FD]' };
    const kind = family(run.name, run.input);
    const [label, tone] = VERBS[kind] ?? ['AGENT', 'bg-[#B392F0]/14 text-[#C4B5FD]'];
    return { label, tone };
  });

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
        <div class="border-t border-white/[0.06] px-2.5 pt-2 pb-2.5">
          <div class="relative ml-2 flex flex-col border-l border-white/[0.1] pl-3">
            <ToolFeed runs={earlier} {liveThinking} />
          </div>
        </div>
      </CollapsiblePanel>
    </div>
  {/if}

  {#if live && activeRun}
    <div class="relative ml-2 border-l border-white/[0.1] pl-3">
      <ToolFeed runs={[activeRun]} {liveThinking} />
    </div>
  {/if}

  <div bind:this={triggerWrap}>
    <CollapsibleTrigger
      class="{rowClass} {open ? 'sticky bottom-0 z-10 bg-[#11141D]' : ''}"
      data-testid={live ? 'live-line' : 'work-fold'}
    >
      {#if live}
        <span class="relative flex h-4 w-4 shrink-0 items-center justify-center" aria-hidden="true">
          <span
            class="{MOTION_CLASS.radarRing} absolute inset-0 rounded-full {line.failed ? 'bg-[#F87171]/25' : 'bg-[#FF7A3D]/25'}"
          ></span>
          <span
            class="{MOTION_CLASS.radarCore} relative h-2 w-2 rounded-full {line.failed
              ? 'bg-[#F87171] shadow-[0_0_8px_#F87171]'
              : 'bg-[#FF7A3D] shadow-[0_0_10px_#FF7A3D]'}"
            data-testid="live-core"
          ></span>
        </span>
        <span
          class="min-w-0 flex-1 truncate font-display text-[13px] font-semibold {line.failed
            ? 'text-[#FCA5A5]'
            : 'text-[#F3F4F8]'}"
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
            class="shrink-0 rounded-md bg-[#181C28] px-2 py-0.5 font-mono text-[11px] text-fg-3 tabular-nums"
          >{open ? 'Hide ' : ''}{earlier.length} earlier call{earlier.length === 1 ? '' : 's'}</span
          >
        {/if}
        <span
          class="shrink-0 rounded-md bg-[#181C28] px-2 py-0.5 font-mono text-[11px] tabular-nums {line.failed
            ? 'text-[#FCA5A5]'
            : 'text-[#FFB37A]'}"
        >{elapsed}</span>
        <ChevronUp
          class="h-3.5 w-3.5 shrink-0 text-fg-4 transition-transform duration-250 ease-[var(--ease-fluid)] {open
            ? 'rotate-180'
            : ''}"
          aria-hidden="true"
        />
      {:else}
        <span
          class="h-2 w-2 shrink-0 rounded-full {fold.failed
            ? 'bg-[#F87171] shadow-[0_0_8px_#F87171]'
            : 'bg-[#3ECF8E] shadow-[0_0_8px_rgba(62,207,142,0.5)]'}"
          aria-hidden="true"
        ></span>
        <span
          class="inline-flex shrink-0 items-center rounded-md px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-[0.04em] {preview.tone}"
        >{preview.label}</span>
        <span class="flex min-w-0 flex-1 flex-col items-start gap-1 sm:flex-row sm:items-center sm:gap-2">
          {#if line.intent && line.intent !== fold.text}
            <span
              class="w-full min-w-0 truncate font-display text-[13px] font-semibold sm:w-auto sm:flex-1 {failed
                ? 'text-[#FCA5A5]'
                : 'text-fg-1'}">{line.intent}</span
            >
          {/if}
          <span
            class="max-w-full shrink-0 truncate rounded-md bg-[#181C28] px-2 py-0.5 font-mono text-[10.5px] tabular-nums sm:text-[11px] {failed
              ? 'text-[#FCA5A5]'
              : 'text-fg-3'}">{fold.text}</span
          >
        </span>
        <ChevronUp
          class="h-3.5 w-3.5 shrink-0 text-fg-4 transition-transform duration-250 ease-[var(--ease-fluid)] {open
            ? 'rotate-180'
            : ''}"
          aria-hidden="true"
        />
      {/if}
    </CollapsibleTrigger>
  </div>
</Collapsible>
