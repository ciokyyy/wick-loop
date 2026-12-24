<script lang="ts">
  import { tick } from 'svelte';
  import { get } from 'svelte/store';
  import { Spring } from 'svelte/motion';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import type { FeedState } from '$lib/feed';
import { createSpring, isReducedMotion, springConfig, viewSwap } from '$lib/motion';
  import type { OpenUIAction } from '$lib/openui/ActionBar.svelte';
  import { createGrillPairing, grillKey } from '$lib/openui/grill';
  import { parseOpenUI } from '$lib/openui/library';
  import FeedRows, {
    copyMessage,
    feedSegments,
    isReportSeg,
    type FeedSegment
  } from './FeedRows.svelte';
  import EmptyState from './EmptyState.svelte';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  let {
    feed,
    projectId = '',
    sessionId = '',
    hydrating = false,
    hasMore = false,
    loadingMore = false,
    liveThinking = true,
    findJump = null,
    onloadmore = null,
    onaction = null
  }: {
    feed: FeedState;
    projectId?: string;
    sessionId?: string;
    hydrating?: boolean;
    hasMore?: boolean;
    loadingMore?: boolean;
    liveThinking?: boolean;
    findJump?: { id: string; n: number } | null;
    onloadmore?: (() => Promise<void>) | null;
    onaction?: OpenUIAction | null;
  } = $props();
  let scroller: HTMLDivElement;
  let stick = $state(true);
  let missed = $state(0);
  const missedSpring = createSpring(0, 'tactile');
  const arrowSpring = new Spring(0, springConfig('snappy'));

  $effect(() => {
    missedSpring.target = missed > 0 ? 1 : 0;
    arrowSpring.target = missed > 0 ? 1 : 0;
  });

  function copyCode(event: MouseEvent) {
    const button = (event.target as HTMLElement | null)?.closest<HTMLButtonElement>('[data-copy-code]');
    if (!button) return;
    const code = button.closest('.md-code')?.querySelector('pre')?.textContent ?? '';
    void copyMessage(code, button);
  }

  const codeCopy = (node: HTMLElement) => {
    node.addEventListener('click', copyCode);
    return { destroy: () => node.removeEventListener('click', copyCode) };
  };

  const known = new Set<string>();
  let arrived = $state<Set<string>>(new Set());
  let first = true;
  $effect.pre(() => {
    const fresh = feed.items.filter((item) => !known.has(item.id));
    if (!first && !stick && !hydrating && fresh.length > 0) missed += fresh.length;
    arrived = first || hydrating || fresh.length > 2 ? new Set() : new Set(fresh.map((item) => item.id));
    fresh.forEach((item) => known.add(item.id));
    first = false;
  });
  const segs = $derived(feedSegments(feed.items));
  const segHas = (id: string, seg: FeedSegment) =>
    seg.type === 'item'
      ? seg.item.id === id
      : seg.type === 'tools'
        ? seg.id === id
        : seg.items.some((item) => item.id === id);
  let opened = $state<Set<string>>(new Set());
  const toggle = (id: string) =>
    (opened = new Set(opened.has(id) ? [...opened].filter((key) => key !== id) : [...opened, id]));

  const virtualizer = createVirtualizer({
    count: 0,
    getScrollElement: () => scroller,
    estimateSize: () => 110,
    overscan: 6,
    getItemKey: (index: number) => {
      const seg = segs[index];
      return seg ? (seg.type === 'item' ? seg.item.id : seg.id) : index;
    }
  });
  const rows = $derived(
    $virtualizer.getVirtualItems().filter((row) => row.index >= 0 && row.index < segs.length)
  );
  const total = $derived($virtualizer.getTotalSize());

  $effect(() => {
    get(virtualizer).setOptions({ count: segs.length });
  });

  function onscroll() {
    const el = scroller;
    if (!el) return;
    stick = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
    if (stick) missed = 0;
  }

  /** Register a mounted row with the virtualizer so its real height is recorded, and drop it on
   *  unmount. An action, because a row element is what the API wants, not a bindable. */
  const measureRow = (node: HTMLElement) => {
    const instance = get(virtualizer);
    instance.measureElement(node);
    return { destroy: () => instance.measureElement(null) };
  };

  let flash = $state<string | null>(null);
  let jumpSeen = 0;
  $effect(() => {
    const jump = findJump;
    if (!jump || jump.n === jumpSeen) return;
    jumpSeen = jump.n;
    const index = segs.findIndex((seg) => segHas(jump.id, seg));
    if (index < 0) return;
    stick = false;
    get(virtualizer).scrollToIndex(index, { align: 'start' });
    flash = jump.id;
    const timer = setTimeout(() => {
      if (flash === jump.id) flash = null;
    }, 1600);
    return () => clearTimeout(timer);
  });

  function toTail() {
    stick = true;
    missed = 0;
    if (typeof scroller.scrollTo === 'function') {
      scroller.scrollTo({
        top: scroller.scrollHeight,
        behavior: isReducedMotion() ? 'auto' : 'smooth'
      });
    } else {
      scroller.scrollTop = scroller.scrollHeight;
    }
    void tick().then(() => {
      if (stick && scroller) scroller.scrollTop = scroller.scrollHeight;
    });
  }

  $effect(() => {
    if (!scroller || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => {
      if (stick && scroller) scroller.scrollTop = scroller.scrollHeight;
    });
    observer.observe(scroller);
    return () => observer.disconnect();
  });

  async function loadEarlier() {
    const el = scroller;
    if (!el || !onloadmore) return;
    stick = false;
    const before = el.scrollHeight;
    await onloadmore();
    await tick();
    el.scrollTop += el.scrollHeight - before;
  }

  $effect(() => {
    feed.items.length;
    feed.items.at(-1)?.text;
    if (stick && scroller) {
      queueMicrotask(() => {
        if (stick && scroller) scroller.scrollTop = scroller.scrollHeight;
      });
    }
  });
  const readGrillKey = (source: string, closed: boolean): string | null => {
    if (!closed) return null;
    try {
      const parsed = parseOpenUI(source);
      const root = parsed.root;
      if (!root || root.type !== 'element' || root.typeName !== 'Grill') return null;
      if (parsed.meta.incomplete) return null;
      if (parsed.meta.errors.some((error) => error.severity !== 'warning')) return null;
      const questions = root.props.questions;
      if (!Array.isArray(questions)) return null;
      const title =
        typeof root.props.title === 'string' && root.props.title.trim() ? root.props.title : 'Grill';
      return grillKey(title, questions.length);
    } catch {
      return null;
    }
  };
  const grillPairing = createGrillPairing(readGrillKey);
  const replySignature = $derived(
    JSON.stringify(
      feed.items
        .filter((item) => item.kind === 'user' || item.kind === 'steer')
        .map((item) => [item.id, item.text ?? ''])
    )
  );
  const pairing = $derived(grillPairing.pair(feed.items, replySignature));
</script>

<div class="relative flex min-h-0 flex-1 flex-col">
  <div
    bind:this={scroller}
    {onscroll}
    data-testid="feed-scroller"
    use:codeCopy
    class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-4 pt-4 pb-6"
  >
    {#if hasMore}
      <div class="mb-3 flex justify-center">
        <button
          class="btn text-[12px]"
          onclick={() => void loadEarlier()}
          disabled={loadingMore}
          data-testid="load-earlier"
        >
          {loadingMore ? 'Loading…' : 'Load earlier'}
        </button>
      </div>
    {/if}

    <div
      class="mx-auto w-full max-w-[820px]"
      style="padding-top:{rows[0]?.start ?? 0}px;padding-bottom:{total - (rows.at(-1)?.end ?? 0)}px"
    >
      {#if hydrating && feed.items.length === 0}
        <div class="grid gap-4 py-2" role="status" aria-label="Loading transcript">
          {#each [0, 1, 2] as idx (idx)}
            <div class="flex gap-3 {idx % 2 ? 'flex-row-reverse' : ''}">
              <span class="skeleton-shimmer size-7 shrink-0 rounded-full"></span>
              <div class="grid min-w-0 flex-1 gap-2 {idx % 2 ? 'justify-items-end' : ''}">
                <span class="skeleton-shimmer h-3 w-24 rounded"></span>
                <span class="skeleton-shimmer h-16 w-full max-w-[560px] rounded-2xl"></span>
              </div>
            </div>
          {/each}
          <span class="sr-only">Loading transcript…</span>
        </div>
      {:else}
        <div class="fade-in">
        {#each rows as row (row.key)}
          {@const seg = segs[row.index]}
          {#if seg}
            <div
              class="flex min-w-0 flex-col rounded-xl pb-0.5 transition-colors duration-[var(--dur-base)]"
              class:bg-surface-2={!!flash && segHas(flash, seg)}
              data-index={row.index}
              data-flash={flash && segHas(flash, seg) ? 'true' : undefined}
              use:measureRow
            >
              <FeedRows
                {seg}
                {feed}
                {sessionId}
                {projectId}
                {liveThinking}
                tail={row.index === segs.length - 1}
                grouped={isReportSeg(segs[row.index - 1]) || isReportSeg(segs[row.index + 1])}
                {arrived}
                {opened}
                ontoggle={toggle}
                {onaction}
                {pairing}
              />
            </div>
          {/if}
        {/each}
        </div>
      {/if}
    </div>

    {#if !hydrating && feed.items.length === 0}
      <div class="mx-auto w-full max-w-[820px] py-10">
        <EmptyState
          icon={MessageSquare}
          title="No messages yet"
          description="Send a prompt to start the Session."
        />
      </div>
    {/if}
  </div>



  {#if !stick}
    <div class="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center" transition:viewSwap|global={{ skip: hydrating }}>
      <button
        type="button"
        class="jump-pill pointer-events-auto inline-flex items-center gap-1.5 rounded-full border border-border bg-surface-1/85 px-3 py-1 text-[12px] font-medium text-fg-2 shadow-popover backdrop-blur-md hover:bg-surface-2"
        onclick={toTail}
      >
        {#if missed > 0}<span class="jump-dot size-1.5 rounded-full bg-brand" style:transform="scale({0.96 + missedSpring.current * 0.04})" aria-hidden="true"></span>{/if}
        {missed > 0 ? `${missed} new · Jump to latest` : 'Jump to latest'}
        <span class="jump-arrow inline-block" style:transform="translateY({arrowSpring.current * 2}px)" aria-hidden="true">↓</span>
      </button>
    </div>
  {/if}

</div>
