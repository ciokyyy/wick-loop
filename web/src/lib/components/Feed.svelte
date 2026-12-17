<script lang="ts">
  import { tick } from 'svelte';
  import { get } from 'svelte/store';
  import { Spring } from 'svelte/motion';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import type { FeedItem, FeedState } from '$lib/feed';
  import { api, sessionFileBase } from '$lib/api';
  import { fileEmbeds } from '$lib/fileEmbeds';
  import { renderMarkdown } from '$lib/markdown';
  import {
    arrive,
    createSpring,
    fadeAt,
    isReducedMotion,
    launch,
    popPanel,
    rise,
    slideUp,
    springConfig,
    staggerDelay,
    viewSwap
  } from '$lib/motion';
  import { segments, turnFilesFor } from '$lib/toolRuns';
  import TurnFiles from './TurnFiles.svelte';
  import { toast } from '@ui-sdk/svelte/toast';
  import Icon from './Icon.svelte';
  import WorkFold from './WorkFold.svelte';
  import SubagentReport from './SubagentReport.svelte';
  import RetryRow from './RetryRow.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import OpenUIBlock from '$lib/openui/OpenUIBlock.svelte';
  import { splitOpenUIBlocks } from '$lib/openui/parser';

  let {
    feed,
    projectId = '',
    sessionId = '',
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
    hasMore?: boolean;
    loadingMore?: boolean;
    liveThinking?: boolean;
    findJump?: { id: string; n: number } | null;
    onloadmore?: (() => Promise<void>) | null;
    onaction?: ((prompt: string) => void | Promise<void>) | null;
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

  async function copyMessage(text: string, button: HTMLButtonElement) {
    try {
      await navigator.clipboard?.writeText(text);
    } catch {
      return;
    }
    button.classList.add('copied');
    toast.success('Copied');
    setTimeout(() => {
      if (button.isConnected) button.classList.remove('copied');
    }, 1600);
  }

  async function handleAction(prompt: string) {
    if (onaction) {
      try {
        await onaction(prompt);
      } catch (error) {
        toast.error(error instanceof Error ? error.message : 'Action failed');
      }
      return;
    }
    if (sessionId) {
      try {
        if (feed.status === 'working') await api.steer(sessionId, prompt, []);
        else await api.prompt(sessionId, prompt, []);
        toast.success('Sent');
      } catch (error) {
        toast.error(error instanceof Error ? error.message : 'Could not send action');
      }
      return;
    }
    try {
      await navigator.clipboard?.writeText(prompt);
      toast.success('Copied prompt');
    } catch {
      toast.error('Could not copy prompt');
    }
  }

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

  const routeLabel = (route?: string) =>
    route === 'injected'
      ? 'injected'
      : route === 'idle'
        ? 'sent at idle'
        : route === 'cap'
          ? 'reminder cap'
          : 'queued';
  const isReminder = (item: FeedItem) =>
    item.route === 'cap' || (item.text ?? '').startsWith('Reminder ');
  const isSpawnNotice = (item: FeedItem) =>
    item.kind === 'notice' &&
    (item.action === 'subagent_created' || (item.text ?? '').trimEnd().endsWith('Session opened.'));
  const isBackgroundNotice = (item: FeedItem) => item.kind === 'notice' && (item.text ?? '').startsWith('background ');
  const noticeLines = (item: FeedItem) => {
    const [title, ...rest] = (item.text ?? '').split('\n');
    return { title, detail: rest.join('\n') };
  };

  type FeedSegment =
    | ReturnType<typeof segments>[number]
    | { type: 'spawns'; id: string; items: FeedItem[] };

  const isReportSeg = (seg?: FeedSegment) =>
    seg?.type === 'item' && seg.item.kind === 'steer' && !!seg.item.report;
  const known = new Set<string>();
  let arrived = $state<Set<string>>(new Set());
  let first = true;
  $effect.pre(() => {
    const fresh = feed.items.filter((item) => !known.has(item.id));
    if (!first && !stick && fresh.length > 0) missed += fresh.length;
    arrived = first || fresh.length > 2 ? new Set() : new Set(fresh.map((item) => item.id));
    fresh.forEach((item) => known.add(item.id));
    first = false;
  });
  const pendingSteer = (item: FeedItem) => item.kind === 'steer' && item.route === 'pending';
  const pinned = $derived(feed.items.filter(pendingSteer));
  const segs = $derived.by<FeedSegment[]>(() => {
    const raw = segments(feed.items.filter((item) => !pendingSteer(item)));
    const out: FeedSegment[] = [];
    for (const seg of raw) {
      if (seg.type === 'item' && isSpawnNotice(seg.item)) {
        const prev = out.at(-1);
        if (prev?.type === 'spawns') {
          prev.items.push(seg.item);
        } else {
          out.push({ type: 'spawns', id: seg.item.id, items: [seg.item] });
        }
      } else {
        out.push(seg);
      }
    }
    return out;
  });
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
      {#each rows as row (row.key)}
        {@const seg = segs[row.index]}
        {#if seg}
          <div
            class="flex min-w-0 flex-col rounded-xl pb-0.5 transition-colors duration-300"
            class:bg-surface-2={!!flash && segHas(flash, seg)}
            data-index={row.index}
            data-flash={flash && segHas(flash, seg) ? 'true' : undefined}
            use:measureRow
          >
            {@render segRow(seg, row.index)}
          </div>
        {/if}
      {/each}
    </div>

    <div class="flex flex-col">
      {#each pinned as item, i (item.id)}
        {@render steerBubble(item, !!item.report && (!!pinned[i - 1]?.report || !!pinned[i + 1]?.report))}
      {/each}
    </div>
    {#if feed.items.length === 0}
      <p class="py-10 text-center text-[13px] text-fg-3">
        No messages yet. Send a prompt to start the Session.
      </p>
    {/if}
  </div>



  {#if !stick}
    <div class="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center" transition:viewSwap>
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

{#snippet segRow(seg: FeedSegment, index: number)}
  {#if seg.type === 'tools'}
    <div class="min-w-0" in:rise|global={{ skip: !arrived.has(seg.id) }}>
      <WorkFold
        runs={seg.runs}
        live={seg.running || (feed.status === 'working' && index === segs.length - 1)}
        open={opened.has(seg.id)}
        ontoggle={() => toggle(seg.id)}
        {liveThinking}
      />
    </div>
  {:else if seg.type === 'spawns'}
    {@render spawnSeg(seg)}
  {:else}
    {@render feedItemRow(seg.item, index)}
  {/if}
{/snippet}

{#snippet feedItemRow(item: FeedItem, index: number)}
  {#if item.kind === 'user'}
    {@render userBubble(item)}
  {:else if item.kind === 'assistant'}
    {@const parts = splitOpenUIBlocks(item.text ?? '')}
    {@const markdownBase = sessionId ? sessionFileBase(sessionId) : ''}
    {@const files = item.live ? [] : turnFilesFor(feed.items, item.id)}
    <div class="group/msg my-1.5 min-w-0 w-full" in:arrive|global={{ skip: !arrived.has(item.id), delay: staggerDelay([...arrived].indexOf(item.id)) }}>
      {#each parts as part, partIndex (partIndex)}
        {#if part.kind === 'openui'}
          <OpenUIBlock source={part.source} closed={part.closed || !item.live} onaction={handleAction} />
        {:else}
          {@const html = renderMarkdown(part.text, markdownBase)}
          <div class="md min-w-0 w-full text-[15px]" use:fileEmbeds={html}>
            {@html html}
            {#if item.live && partIndex === parts.length - 1}<span class="stream-beam" aria-hidden="true"></span>{/if}
          </div>
        {/if}
      {/each}
      {#if item.live && parts.at(-1)?.kind === 'openui'}<span class="stream-beam" aria-hidden="true"></span>{/if}
      {#if files.length > 0}<TurnFiles {files} />{/if}
      <div
        class="mt-1 flex items-center gap-1 text-[11px] text-fg-4 opacity-0 transition-opacity group-hover/msg:opacity-100 focus-within:opacity-100 max-sm:justify-end max-sm:opacity-100"
      >
        <button
          type="button"
          class="copy-btn inline-flex h-6 items-center gap-1 rounded-md px-1.5 transition-colors hover:bg-surface-2 hover:text-fg-1 max-sm:opacity-100"
          aria-label="Copy message"
          onclick={(event) => void copyMessage(item.text ?? '', event.currentTarget)}
        >
          <Copy class="size-3.5" />
          <span class="copy-label max-sm:hidden">Copy</span>
        </button>
      </div>
    </div>
  {:else if item.kind === 'compression'}
    {@render compressionRow(item)}
  {:else if item.kind === 'steer'}
    {@render steerBubble(item, isReportSeg(segs[index - 1]) || isReportSeg(segs[index + 1]))}
  {:else if item.kind === 'notice' && item.route === 'retry'}
    <div in:rise|global={{ skip: !arrived.has(item.id) }}>
      <RetryRow text={item.text} retry={item.retry} detail={item.detail} progress={item.retryProgress} />
    </div>
  {:else if isBackgroundNotice(item)}
    {@render backgroundNoticeRow(item)}
  {:else if item.kind === 'notice'}
    {@render noticeRow(item)}
  {:else if item.kind === 'error'}
    <div
      class="my-2 max-h-28 min-w-0 overflow-y-auto rounded-xl border border-[#F87171]/25 bg-[#1B1216] px-2.5 py-2 text-[12px] leading-[1.5] whitespace-pre-wrap text-[#FCA5A5] [overflow-wrap:anywhere]"
      in:rise|global={{ skip: !arrived.has(item.id) }}
    >{item.text}</div>
  {/if}
{/snippet}

{#snippet userBubble(item: FeedItem)}
  <div class="group/msg my-1.5 self-end" in:launch|global={{ skip: !arrived.has(item.id), delay: staggerDelay([...arrived].indexOf(item.id)) }}>
    <div class="max-w-[85vw] rounded-2xl rounded-br-sm border border-white/[0.11] bg-[#181C28] px-4 py-3 text-[13.5px] leading-relaxed text-[#F3F4F8] shadow-[inset_0_1px_0_rgba(255,255,255,0.07)] sm:max-w-[85%]">
      <p class="whitespace-pre-wrap [overflow-wrap:anywhere]">{item.text}</p>
      {#if item.imagesCount}
        <div class="mt-2 flex gap-2">
          <div
            class="grid h-16 w-16 place-items-center rounded-lg border border-border bg-surface-1 px-1 text-center text-[11px] text-fg-3"
          >{item.imagesCount} image{item.imagesCount === 1 ? '' : 's'}</div>
        </div>
      {/if}
    </div>
    <div
      class="mt-1 flex items-center justify-end gap-1 text-[11px] text-fg-4 opacity-0 transition-opacity group-hover/msg:opacity-100 focus-within:opacity-100 max-sm:opacity-100"
    >
      <button
        type="button"
        class="copy-btn inline-flex h-6 items-center gap-1 rounded-md px-1.5 text-fg-4 transition-colors hover:bg-surface-2 hover:text-fg-1"
        aria-label="Copy message"
        onclick={(event) => void copyMessage(item.text ?? '', event.currentTarget)}
      >
        <Copy class="size-3.5" />
        <span class="copy-label">Copy</span>
      </button>
    </div>
  </div>
{/snippet}

{#snippet compressionRow(item: FeedItem)}
  <div class="my-0.5" in:rise|global={{ skip: !arrived.has(item.id) }}>
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 text-left select-none transition-colors hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px]"
      aria-expanded={opened.has(item.id)}
      onclick={() => toggle(item.id)}
    >
      <span class="flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
        <span class="h-[5px] w-[5px] rounded-full bg-fg-4"></span>
      </span>
      <span class="shrink-0 text-[13px] text-[#C6CCE0]">Context</span>
      <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4">{item.text}</span>
      {#if item.meta}
        <span class="shrink-0 text-xs text-fg-4 tabular-nums">{item.meta}</span>
      {/if}
      <span
        class="shrink-0 text-[13px] leading-none text-fg-4 transition-transform duration-100 {opened.has(item.id)
          ? 'rotate-90 opacity-100'
          : 'opacity-40 group-hover/row:opacity-100'}"
        aria-hidden="true"
      >›</span>
    </button>
    {#if opened.has(item.id)}
      <div
        class="expanded-box min-w-0 max-w-full overflow-x-auto [overflow-wrap:anywhere] bg-code-bg border border-code-border rounded-lg p-2.5 my-1 font-mono text-[12px] text-fg-1 whitespace-pre-wrap"
      >{item.body || item.text || '(no details)'}</div>
    {/if}
  </div>
{/snippet}

{#snippet steerBubble(item: FeedItem, grouped = false)}
  {#if item.report}
    <SubagentReport report={item.report} route={item.route} {projectId} {grouped} />
  {:else}
  <div class="flex w-full justify-end">
    <div class="group/steer my-1.5 max-w-[85%] text-right" in:slideUp|global={{ skip: !arrived.has(item.id) }}>
      <div class="inline-block rounded-2xl border border-brand/25 bg-[#181C28] px-4 py-2 text-left whitespace-pre-wrap shadow-[inset_0_1px_0_rgba(255,255,255,0.07)] [overflow-wrap:anywhere]">
        {item.text}
        {#if item.imagesCount}
          <div class="mt-1 text-[11px] text-fg-3">
            {item.imagesCount} image{item.imagesCount === 1 ? '' : 's'}
          </div>
        {/if}
      </div>
      <div class="mt-1 flex items-center justify-end gap-1.5 text-[11px] text-fg-3">
        <span>Steer</span>
        <span class={item.route === 'pending' ? 'chip shrink-0 text-status-needs' : 'chip shrink-0 text-status-done'}>
          {routeLabel(item.route)}
        </span>
      </div>
    </div>
  </div>
  {/if}
{/snippet}
{#snippet spawnSeg(seg: Extract<FeedSegment, { type: 'spawns' }>)}
  {#if seg.items.length === 1}
    <div
      class="my-1 flex min-h-[32px] items-center gap-2.5 rounded-lg border border-white/[0.08] bg-[#11141D]/90 px-2.5 py-1 text-[13px] text-[#C6CCE0] shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]"
      data-testid="spawn-notice"
      in:fadeAt|global={{ skip: !arrived.has(seg.id) }}
    >
      <span class="flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
        <span class="h-[5px] w-[5px] rounded-full {seg.items[0].route === 'pending' ? 'bg-status-needs' : 'bg-fg-4'}"></span>
      </span>
      <span class="min-w-0 flex-1 truncate">{seg.items[0].text}</span>
    </div>
  {:else}
    <div class="my-0.5" data-testid="spawn-group" in:fadeAt|global={{ skip: !arrived.has(seg.id) }}>
      <button
        type="button"
        class="group/row flex min-h-[32px] w-full items-center gap-2.5 rounded-xl px-2 py-0.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none"
        aria-expanded={opened.has(seg.id)}
        onclick={() => toggle(seg.id)}
      >
        <span class="flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
          <span class="h-[5px] w-[5px] rounded-full bg-fg-4"></span>
        </span>
        <span class="min-w-0 flex-1 truncate text-[13px] text-[#C6CCE0]">{seg.items.length} sub-agents opened</span>
        <span
          class="shrink-0 text-[13px] leading-none text-fg-3 transition-transform duration-100 {opened.has(seg.id)
            ? 'rotate-90 opacity-100'
            : 'opacity-50 group-hover/row:opacity-100'}"
          aria-hidden="true"
        >›</span>
      </button>
      {#if opened.has(seg.id)}
        <ul class="my-0.5 ml-2 space-y-0.5 border-l border-white/[0.1] pl-3">
          {#each seg.items as child (child.id)}
            <li class="flex min-w-0 items-center gap-2 py-0.5 text-[12px] text-fg-3">
              <span class="h-[4px] w-[4px] shrink-0 rounded-full bg-fg-4" aria-hidden="true"></span>
              <span class="min-w-0 flex-1 truncate">{child.text}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet backgroundNoticeRow(item: FeedItem)}
  {@const lines = noticeLines(item)}
  <div
    class="my-1.5 min-w-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#11141D] text-[13px] text-[#C6CCE0] shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]"
    data-testid="background-notice"
    transition:popPanel|global={{ skip: !arrived.has(item.id) }}
  >
    <div class="flex min-h-[40px] items-center gap-2.5 px-3 py-2">
      <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-fg-4" aria-hidden="true"></span>
      <span class="min-w-0 flex-1">{lines.title}</span>
      {#if item.route === 'pending'}<span class="chip shrink-0 text-status-needs">{routeLabel(item.route)}</span>{/if}
    </div>
    {#if lines.detail}
      <div class="border-t border-white/[0.06] px-3 py-2 pl-[34px] font-mono text-[11px] leading-4 break-all text-fg-4" data-testid="background-notice-log">{lines.detail}</div>
    {/if}
  </div>
{/snippet}

{#snippet noticeRow(item: FeedItem)}
  <div
    class="my-1.5 flex items-center gap-2 rounded-xl border bg-[#11141D]/90 px-3.5 py-2 text-[13px] text-[#C6CCE0] shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] {isReminder(
      item
    )
      ? 'border-dashed border-fg-3'
      : 'border-white/[0.08]'}"
    data-reminder={isReminder(item) ? 'true' : undefined}
    transition:popPanel|global={{ skip: !arrived.has(item.id) }}
  >
    <span class="min-w-0 flex-1">{item.text}</span>
    <span
      class={`chip shrink-0 whitespace-nowrap ${item.route === 'pending' ? 'text-status-needs' : 'text-status-done'}`}
    >{routeLabel(item.route)}</span>
  </div>
{/snippet}

</div>
