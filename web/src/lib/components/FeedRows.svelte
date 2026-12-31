<script module lang="ts">
  import type { FeedItem } from '$lib/feed';
  import { toast } from '$lib/toast';
  import { segments } from '$lib/toolRuns';

  export type FeedSegment =
    | ReturnType<typeof segments>[number]
    | { type: 'spawns'; id: string; items: FeedItem[] }
    | { type: 'batch'; id: string; batch: string; items: FeedItem[] };

  const isSpawnNotice = (item: FeedItem) =>
    item.kind === 'notice' &&
    (item.action === 'subagent_created' || (item.text ?? '').trimEnd().endsWith('Session opened.'));

  export function feedSegments(items: FeedItem[]): FeedSegment[] {
    const out: FeedSegment[] = [];
    for (const seg of segments(items)) {
      if (seg.type === 'item' && isSpawnNotice(seg.item)) {
        const prev = out.at(-1);
        if (prev?.type === 'spawns') {
          prev.items.push(seg.item);
        } else {
          out.push({ type: 'spawns', id: seg.item.id, items: [seg.item] });
        }
      } else if (seg.type === 'item' && seg.item.kind === 'steer' && seg.item.report && seg.item.batch) {
        const prev = out.at(-1);
        if (prev?.type === 'batch' && prev.batch === seg.item.batch) {
          prev.items.push(seg.item);
        } else {
          out.push({ type: 'batch', id: seg.item.id, batch: seg.item.batch, items: [seg.item] });
        }
      } else {
        out.push(seg);
      }
    }
    return out;
  }

  export const isReportSeg = (seg?: FeedSegment) =>
    seg?.type === 'batch' || (seg?.type === 'item' && seg.item.kind === 'steer' && !!seg.item.report);

  export async function copyMessage(text: string, button: HTMLButtonElement) {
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
</script>

<script lang="ts">
  import { hermesBody, type FeedState } from '$lib/feed';
  import { api, sessionFileBase } from '$lib/api';
  import { fileEmbeds } from '$lib/fileEmbeds';
  import { renderMarkdown } from '$lib/markdown';
  import {
    arrive,
    collapse,
    fadeAt,
    launch,
    popPanel,
    rise,
    slideUp,
    staggerDelay
  } from '$lib/motion';
  import { turnFilesFor } from '$lib/toolRuns';
  import TurnFiles from './TurnFiles.svelte';
  import WorkFold from './WorkFold.svelte';
  import SubagentReport from './SubagentReport.svelte';
  import RetryRow from './RetryRow.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import OpenUIBlock from '$lib/openui/OpenUIBlock.svelte';
  import type { OpenUIAction, OpenUIActionResult } from '$lib/openui/ActionBar.svelte';
  import type { GrillPairing } from '$lib/openui/grill';
  import { splitOpenUIBlocks, stripNotifyBlocks } from '$lib/openui/parser';

  let {
    seg,
    feed,
    projectId = '',
    sessionId = '',
    liveThinking = true,
    tail = false,
    grouped = false,
    arrived,
    opened,
    ontoggle,
    onaction = null,
    pairing
  }: {
    seg: FeedSegment;
    feed: FeedState;
    projectId?: string;
    sessionId?: string;
    liveThinking?: boolean;
    tail?: boolean;
    grouped?: boolean;
    arrived: Set<string>;
    opened: Set<string>;
    ontoggle: (id: string) => void;
    onaction?: OpenUIAction | null;
    pairing: GrillPairing;
  } = $props();

  async function handleAction(prompt: string): Promise<OpenUIActionResult | void> {
    if (onaction) {
      try {
        const result = await onaction(prompt);
        return result ?? { ok: true };
      } catch (error) {
        const message = error instanceof Error ? error.message : 'Action failed';
        toast.error(message);
        return { ok: false, message };
      }
    }
    if (sessionId) {
      try {
        const steering = feed.status === 'working';
        if (steering) await api.steer(sessionId, prompt, []);
        else await api.prompt(sessionId, prompt, []);
        return { ok: true };
      } catch (error) {
        const message = error instanceof Error ? error.message : 'Could not send action';
        toast.error(message);
        return { ok: false, message };
      }
    }
    try {
      await navigator.clipboard?.writeText(prompt);
      toast.success('Copied prompt');
      return { ok: true };
    } catch {
      toast.error('Could not copy prompt');
      return { ok: false, message: 'Could not copy prompt' };
    }
  }

  const routeLabel = (route?: string) =>
    route === 'injected'
      ? 'injected'
      : route === 'idle'
        ? 'sent at idle'
        : route === 'cap'
          ? 'reminder cap'
          : 'queued';
  let grillOpen = $state(new Set<string>());
  const toggleGrillRow = (id: string) =>
    (grillOpen = new Set(grillOpen.has(id) ? [...grillOpen].filter((key) => key !== id) : [...grillOpen, id]));
  const grillReply = (itemId: string, partIndex: number) => {
    const key = pairing.keysByAssistant.get(itemId)?.[partIndex] ?? null;
    return key ? (pairing.replyForBlock.get(itemId + key) ?? null) : null;
  };
  const isReminder = (item: FeedItem) =>
    item.route === 'cap' || (item.text ?? '').startsWith('Reminder ');
  const isBackgroundNotice = (item: FeedItem) => item.kind === 'notice' && (item.text ?? '').startsWith('background ');
  const noticeLines = (item: FeedItem) => {
    const [title, ...rest] = (item.text ?? '').split('\n');
    return { title, detail: rest.join('\n') };
  };
</script>

{#if seg.type === 'tools'}
  <div class="min-w-0" in:rise|global={{ skip: !arrived.has(seg.id) }}>
    <WorkFold
      runs={seg.runs}
      live={seg.running || (feed.status === 'working' && tail)}
      open={opened.has(seg.id)}
      ontoggle={() => ontoggle(seg.id)}
      {liveThinking}
    />
  </div>
{:else if seg.type === 'spawns'}
  {@render spawnSeg(seg)}
{:else if seg.type === 'batch'}
  <SubagentReport items={seg.items} batch={seg.batch} {projectId} {grouped} />
{:else}
  {@render feedItemRow(seg.item)}
{/if}

{#snippet feedItemRow(item: FeedItem)}
  {@const fromHermes = item.kind === 'user' || item.kind === 'steer' ? hermesBody(item.text) : undefined}
  {#if fromHermes !== undefined}
    {@render hermesRow(item, fromHermes)}
  {:else if item.kind === 'user'}
    {@render userBubble(item)}
  {:else if item.kind === 'assistant'}
    {@const parts = splitOpenUIBlocks(item.text ?? '')}
    {#if parts.length > 0}
      {@const markdownBase = sessionId ? sessionFileBase(sessionId) : ''}
      {@const files = item.live ? [] : turnFilesFor(feed.items, item.id, feed.status !== 'working')}
      {@const copyText = stripNotifyBlocks(item.text ?? '').trim()}
      <div class="group/msg my-1.5 min-w-0 w-full" in:arrive|global={{ skip: !arrived.has(item.id), delay: staggerDelay([...arrived].indexOf(item.id)) }}>
        {#each parts as part, partIndex (partIndex)}
          {#if part.kind === 'openui'}
            <OpenUIBlock source={part.source} closed={part.closed || !item.live} onaction={handleAction} reply={grillReply(item.id, partIndex)} />
          {:else}
            {@const html = renderMarkdown(part.text, markdownBase)}
            <div class="md min-w-0 w-full text-[13.5px]" use:fileEmbeds={html}>
              {@html html}
              {#if item.live && partIndex === parts.length - 1}<span class="stream-beam" aria-hidden="true"></span>{/if}
            </div>
          {/if}
        {/each}
        {#if item.live && parts.at(-1)?.kind === 'openui'}<span class="stream-beam" aria-hidden="true"></span>{/if}
        {#if files.length > 0}<TurnFiles {files} />{/if}
        {#if copyText}
          <div
            class="mt-1 flex items-center gap-1 text-[11px] text-fg-4 opacity-0 transition-opacity group-hover/msg:opacity-100 focus-within:opacity-100 max-sm:justify-end max-sm:opacity-100"
          >
            <button
              type="button"
              class="copy-btn inline-flex h-6 items-center gap-1 rounded-md px-1.5 transition-colors hover:bg-surface-2 hover:text-fg-1 max-sm:opacity-100"
              aria-label="Copy message"
              onclick={(event) => void copyMessage(copyText, event.currentTarget)}
            >
              <Copy class="size-3.5" />
              <span class="copy-label max-sm:hidden">Copy</span>
            </button>
          </div>
        {/if}
      </div>
    {/if}
  {:else if item.kind === 'compression'}
    {@render compressionRow(item)}
  {:else if item.kind === 'steer'}
    {@render steerBubble(item, grouped)}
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
      class="my-2 max-h-28 min-w-0 overflow-y-auto rounded-xl border border-status-failed/25 bg-status-failed-soft px-2.5 py-2 text-[12px] leading-[1.5] whitespace-pre-wrap text-failed-fg-soft [overflow-wrap:anywhere]"
      in:rise|global={{ skip: !arrived.has(item.id) }}
    >{item.text}</div>
  {/if}
{/snippet}

{#snippet grillAnswerRow(item: FeedItem)}
  <div class="flex w-full justify-end">
    <div class="group/grill my-1.5 flex max-w-[85%] flex-col items-end text-right">
      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-full border border-white/[0.11] bg-surface-raised px-3 py-1 text-[12px] leading-5 text-fg-2 shadow-[inset_0_1px_0_rgba(255,255,255,0.07)] transition-colors hover:bg-surface-2 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)]"
        aria-expanded={grillOpen.has(item.id)}
        aria-controls={`grill-answers-${item.id}`}
        data-testid="grill-answers-sent"
        onclick={() => toggleGrillRow(item.id)}
      >
        <Check class="size-3.5 shrink-0 text-status-done" aria-hidden="true" />
        <span>Answers sent</span>
        {#if item.kind === 'steer'}
          <span class="text-fg-3">Steer</span>
          <span class={item.route === 'pending' ? 'chip shrink-0 text-status-needs' : 'chip shrink-0 text-status-done'}>
            {routeLabel(item.route)}
          </span>
        {/if}
      </button>
      {#if grillOpen.has(item.id)}
        <div
          id={`grill-answers-${item.id}`}
          class="mt-1 w-fit max-w-[85vw] rounded-2xl rounded-br-sm border border-white/[0.11] bg-surface-raised px-4 py-3 text-left text-[13.5px] leading-relaxed text-fg-1 [overflow-wrap:anywhere] sm:max-w-full"
        >
          <p class="whitespace-pre-wrap [overflow-wrap:anywhere]">{item.text}</p>
          <div class="mt-1 flex items-center justify-end gap-1 text-[11px] text-fg-4">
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
      {/if}
    </div>
  </div>
{/snippet}

{#snippet userBubble(item: FeedItem)}
  <div class="group/msg my-1.5 flex w-full justify-end flex-col items-end" in:launch|global={{ skip: !arrived.has(item.id), delay: staggerDelay([...arrived].indexOf(item.id)) }}>
    {#if pairing.pairedReplies.has(item.id)}
      {@render grillAnswerRow(item)}
      {#if item.imagesCount}
        <div class="mt-2 flex gap-2">
          <div
            class="grid h-16 w-16 place-items-center rounded-lg border border-border bg-surface-1 px-1 text-center text-[11px] text-fg-3"
          >{item.imagesCount} image{item.imagesCount === 1 ? '' : 's'}</div>
        </div>
      {/if}
    {:else}
      <div class="max-w-[85%] wrap-break-word rounded-2xl rounded-br-sm border border-white/[0.11] bg-surface-raised px-4 py-3 text-[13.5px] leading-relaxed text-fg-1 shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]">
        <p class="whitespace-pre-wrap">{item.text}</p>
        {#if item.voice}
          <div class="mt-1.5 flex">
            <span class="inline-flex items-center rounded-md border border-white/[0.1] bg-white/[0.04] px-1.5 py-px font-mono text-[9.5px] tracking-wide text-fg-3 uppercase">Voice</span>
          </div>
        {/if}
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
    {/if}
  </div>
{/snippet}

{#snippet hermesRow(item: FeedItem, body: string)}
  <div class="my-1.5" data-testid="hermes-message" in:rise|global={{ skip: !arrived.has(item.id) }}>
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-lg border border-white/[0.08] bg-surface-card/90 px-2.5 text-left select-none transition-colors hover:bg-surface-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)] sm:min-h-[32px]"
      aria-expanded={opened.has(item.id)}
      onclick={() => ontoggle(item.id)}
    >
      <span class="shrink-0 text-[13px] text-fg-2">Message from Hermes</span>
      <span class="min-w-0 flex-1 truncate text-[12px] text-fg-4">{body}</span>
      {#if item.route === 'pending'}
        <span class="chip shrink-0 text-status-needs">{routeLabel(item.route)}</span>
      {/if}
      <span
        class="shrink-0 text-[13px] leading-none text-fg-4 transition-transform duration-[var(--dur-micro)] {opened.has(item.id) ? 'rotate-90' : ''}"
        aria-hidden="true"
      >›</span>
    </button>
    {#if opened.has(item.id)}
      <div transition:collapse|global class="md mt-1 min-w-0 rounded-lg border border-border/70 bg-surface-1/90 p-2.5 text-[13.5px] [overflow-wrap:anywhere]">{@html renderMarkdown(body)}</div>
    {/if}
  </div>
{/snippet}

{#snippet compressionRow(item: FeedItem)}
  <div class="my-0.5" in:rise|global={{ skip: !arrived.has(item.id) }}>
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 text-left select-none transition-colors hover:bg-surface-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)] sm:min-h-[32px]"
      aria-expanded={opened.has(item.id)}
      onclick={() => ontoggle(item.id)}
    >
      <span class="flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
        <span class="h-[5px] w-[5px] rounded-full bg-fg-4"></span>
      </span>
      <span class="shrink-0 text-[13px] text-fg-2">Context</span>
      <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4">{item.text}</span>
      {#if item.meta}
        <span class="shrink-0 text-xs text-fg-4 tabular-nums">{item.meta}</span>
      {/if}
      <span
        class="shrink-0 text-[13px] leading-none text-fg-4 transition-transform duration-[var(--dur-micro)] {opened.has(item.id)
          ? 'rotate-90 opacity-100'
          : 'opacity-40 group-hover/row:opacity-100'}"
        aria-hidden="true"
      >›</span>
    </button>
    {#if opened.has(item.id)}
      <div
        transition:collapse|global
        class="expanded-box min-w-0 max-w-full overflow-x-auto [overflow-wrap:anywhere] bg-code-bg border border-code-border rounded-lg p-2.5 my-1 font-mono text-[12px] text-fg-1 whitespace-pre-wrap"
      >{item.body || item.text || '(no details)'}</div>
    {/if}
  </div>
{/snippet}

{#snippet steerBubble(item: FeedItem, isGrouped = false)}
  {#if item.report}
    <SubagentReport report={item.report} route={item.route} {projectId} grouped={isGrouped} />
  {:else if pairing.pairedReplies.has(item.id)}
    <div class="group/steer my-1.5 flex w-full flex-col items-end" in:slideUp|global={{ skip: !arrived.has(item.id) }}>
      {@render grillAnswerRow(item)}
      {#if item.imagesCount}
        <div class="mt-1 text-[11px] text-fg-3">
          {item.imagesCount} image{item.imagesCount === 1 ? '' : 's'}
        </div>
      {/if}
    </div>
  {:else}
  <div class="flex w-full justify-end">
    <div class="group/steer my-1.5 max-w-[85%] text-right" in:slideUp|global={{ skip: !arrived.has(item.id) }}>
      <div class="inline-block rounded-2xl border border-brand/25 bg-surface-raised px-4 py-2 text-left text-[13.5px] whitespace-pre-wrap shadow-[inset_0_1px_0_rgba(255,255,255,0.07)] [overflow-wrap:anywhere]">
        {item.text}
        {#if item.imagesCount}
          <div class="mt-1 text-[11px] text-fg-3">
            {item.imagesCount} image{item.imagesCount === 1 ? '' : 's'}
          </div>
        {/if}
      </div>
      <div class="mt-1 flex items-center justify-end gap-1.5 text-[11px] text-fg-3">
        {#if item.voice}
          <span class="inline-flex items-center rounded-md border border-white/[0.1] bg-white/[0.04] px-1.5 py-px font-mono text-[9.5px] tracking-wide text-fg-3 uppercase">Voice</span>
        {/if}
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
      class="my-1 flex min-h-[32px] items-center gap-2.5 rounded-lg border border-white/[0.08] bg-surface-card/90 px-2.5 py-1 text-[13px] text-fg-2 shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]"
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
        class="group/row flex min-h-[32px] w-full items-center gap-2.5 rounded-xl px-2 py-0.5 text-left transition-colors select-none hover:bg-surface-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)]"
        aria-expanded={opened.has(seg.id)}
        onclick={() => ontoggle(seg.id)}
      >
        <span class="flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
          <span class="h-[5px] w-[5px] rounded-full bg-fg-4"></span>
        </span>
        <span class="min-w-0 flex-1 truncate text-[13px] text-fg-2">{seg.items.length} sub-agents opened</span>
        <span
          class="shrink-0 text-[13px] leading-none text-fg-3 transition-transform duration-[var(--dur-micro)] {opened.has(seg.id)
            ? 'rotate-90 opacity-100'
            : 'opacity-50 group-hover/row:opacity-100'}"
          aria-hidden="true"
        >›</span>
      </button>
      {#if opened.has(seg.id)}
        <ul class="my-0.5 ml-2 space-y-0.5 border-l border-white/[0.1] pl-3" transition:collapse|global>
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
    class="my-1.5 min-w-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-surface-card text-[13px] text-fg-2 shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]"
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
    class="my-1.5 flex items-center gap-2 rounded-xl border bg-surface-card/90 px-3.5 py-2 text-[13px] text-fg-2 shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] {isReminder(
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
