<script lang="ts">
  import { api } from '$lib/api';
  import type { CompressedBlock, ContextBreakdown, UsageRecord } from '$lib/api/types';
  import { percentLabel, sessionHit } from '$lib/cache';
  import { formatTokens } from '$lib/contextMeter';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { Meter, MeterIndicator, MeterTrack } from '@ui-sdk/svelte/meter';
  import {
    ScrollArea,
    ScrollAreaContent,
    ScrollAreaScrollbar,
    ScrollAreaThumb,
    ScrollAreaViewport
  } from '@ui-sdk/svelte/scroll-area';
  import { toast } from '$lib/toast';
  import Archive from '@lucide/svelte/icons/archive';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Button from './ui/button.svelte';

  let { used = null, size = 0, breakdown = null, oncache, sessionId = '' }: {
    used?: number | null; size?: number; breakdown?: ContextBreakdown | null; oncache?: () => void;
    sessionId?: string;
  } = $props();
  const categories = [
    ['system', 'System', 'var(--context-system)'],
    ['toolDefinitions', 'Tool definitions', 'var(--context-tool-definitions)'],
    ['toolCalls', 'Tool calls', 'var(--context-tool-calls)'],
    ['toolResults', 'Tool results', 'var(--context-tool-results)'],
    ['compression', 'Compression', 'var(--context-compression)'],
    ['conversation', 'Conversation', 'var(--context-conversation)']
  ] as const;
  const count = (value: number) => Math.round(value).toLocaleString();
  const share = (key: (typeof categories)[number][0]) => {
    const total = breakdown?.estimatedTokens ?? 0;
    const value = breakdown?.[key] ?? 0;
    const pct = total > 0 ? (value / total) * 100 : 0;
    return value > 0 && pct < 1 ? '<1%' : `${Math.round(pct)}%`;
  };

  const HISTORY = 200;
  let rows = $state<UsageRecord[]>([]);
  let blocks = $state<CompressedBlock[]>([]);
  let totalSaved = $state(0);
  let blocksBusy = $state(false);
  let folding = $state(false);
  let foldNote = $state('');
  let blockSeq = 0;
  const cacheEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.cache'));
  $effect(() => {
    const enabled = cacheEnabled;
    const id = sessionId;
    let live = true;
    if (!enabled || !id) { rows = []; return; }
    api.sessionUsage(id, HISTORY)
      .then((loaded) => { if (live) rows = loaded; })
      .catch(() => {});
    return () => { live = false; };
  });

  async function loadBlocks(id = sessionId) {
    if (!id) return;
    const ticket = ++blockSeq;
    try {
      const loaded = await api.sessionBlocks(id);
      if (ticket !== blockSeq) return;
      blocks = loaded.blocks ?? [];
      totalSaved = loaded.totalSavedTokens ?? 0;
    } catch {
      if (ticket === blockSeq) { blocks = []; totalSaved = 0; }
    }
  }
  $effect(() => {
    const id = sessionId;
    if (!id) { blocks = []; totalSaved = 0; foldNote = ''; return; }
    let live = true;
    api.sessionBlocks(id)
      .then((loaded) => {
        if (!live) return;
        blocks = loaded.blocks ?? [];
        totalSaved = loaded.totalSavedTokens ?? 0;
      })
      .catch(() => { if (live) { blocks = []; totalSaved = 0; } });
    return () => { live = false; };
  });

  async function restore(block: CompressedBlock) {
    if (!sessionId || blocksBusy) return;
    blocksBusy = true;
    try {
      const result = await api.restoreBlock(sessionId, block.blockId);
      toast.success(result.alreadyRestored ? 'Block was already restored' : 'Block restored');
      await loadBlocks();
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : String(cause));
    } finally {
      blocksBusy = false;
    }
  }

  async function foldNow() {
    if (!sessionId || folding) return;
    folding = true;
    foldNote = '';
    try {
      const result = await api.foldSession(sessionId);
      toast.success(result.message || 'Fold queued');
      await loadBlocks();
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      foldNote = message.includes('409')
        ? 'Nothing to fold yet: compression is disabled or there are too few turns.'
        : message;
    } finally {
      folding = false;
    }
  }

  const costPriced = $derived(rows.some((row) => row.costUsd != null || row.savedUsd != null));
  const totalCost = $derived(rows.reduce((sum, row) => sum + (row.costUsd ?? 0), 0));
  const totalSavedUsd = $derived(rows.reduce((sum, row) => sum + (row.savedUsd ?? 0), 0));
  const usd = (value: number) => `$${value < 0.01 && value > 0 ? value.toFixed(4) : value.toFixed(2)}`;
  const hit = $derived(sessionHit(rows));
  const R = 14.5;
  const C = 2 * Math.PI * R;
</script>

<div class="flex flex-col gap-3.5">
  <div class="flex items-center justify-between gap-3 rounded-2xl border border-white/[0.08] bg-surface-card p-3">
    <div class="min-w-0">
      <p class="font-mono text-[10px] tracking-[0.12em] text-fg-4 uppercase">Reported input</p>
      {#if used === null}
        <p class="mt-1 text-[17px] text-fg-2">Not reported yet</p>
      {:else}
        <p class="mt-1 flex flex-wrap items-baseline gap-1.5 text-[17px] font-semibold tabular-nums">{count(used)}
          <span class="text-[12px] font-normal text-fg-3">of {size > 0 ? `${formatTokens(size)} tokens` : 'an unknown window'}</span></p>
      {/if}
    </div>
    {#if cacheEnabled}
    <div class="flex shrink-0 flex-col items-end gap-2.5">
      <div class="flex items-center gap-2.5">
        <span class="inline-flex size-8 shrink-0 items-center justify-center" role="img" aria-label={`Prompt cache hit ${percentLabel(hit)}`} data-testid="cache-ring">
          <svg viewBox="0 0 32 32" class="size-8 -rotate-90" aria-hidden="true">
            <circle cx="16" cy="16" r={R} fill="none" stroke="var(--track)" stroke-width="3" />
            {#if hit !== null}
              <circle cx="16" cy="16" r={R} fill="none" stroke="var(--brand)" stroke-width="3" stroke-linecap="round"
                stroke-dasharray={C} stroke-dashoffset={C * (1 - hit / 100)} />
            {/if}
          </svg>
        </span>
        <div class="flex flex-col">
          <span class="text-[17px] font-semibold tabular-nums">{percentLabel(hit)}</span>
          <span class="text-[11px] font-medium text-fg-3">Cache hit</span>
        </div>
      </div>
      {#if oncache}
        <Button onclick={() => oncache()}>Prompt cache</Button>
      {/if}
    </div>
    {/if}
  </div>

  {#if cacheEnabled && (rows.length > 0 || costPriced)}
    <div class="grid grid-cols-2 gap-2" aria-label="Session cost">
      <div class="rounded-2xl border border-white/[0.08] bg-surface-card px-3 py-2">
        <p class="font-mono text-[10px] tracking-[0.08em] text-fg-4 uppercase">Cost</p>
        <p class="mt-0.5 text-[15px] font-semibold tabular-nums text-fg-1" data-testid="session-cost">
          {costPriced ? usd(totalCost) : '—'}
        </p>
      </div>
      <div class="rounded-2xl border border-white/[0.08] bg-surface-card px-3 py-2">
        <p class="font-mono text-[10px] tracking-[0.08em] text-fg-4 uppercase">Cache saved</p>
        <p class="mt-0.5 text-[15px] font-semibold tabular-nums text-status-done" data-testid="session-saved">
          {costPriced ? usd(totalSavedUsd) : '—'}
        </p>
      </div>
    </div>
  {/if}

  {#if sessionId}
    <div class="rounded-2xl border border-white/[0.08] bg-surface-card p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <p class="flex items-center gap-1.5 font-mono text-[10px] tracking-[0.12em] text-fg-4 uppercase">
          <Archive class="size-3.5" /> Compressed blocks
          {#if blocks.length > 0}
            <span class="rounded-full border border-white/10 bg-white/5 px-1.5 py-0.5 font-mono text-[10px] normal-case text-fg-3">{blocks.length}</span>
          {/if}
        </p>
        <button
          type="button"
          class="ui-press inline-flex items-center gap-1.5 rounded-full border border-brand/30 bg-brand/15 px-2.5 py-1 text-[11px] font-medium text-accent-local-fg transition-colors hover:bg-brand/20 disabled:opacity-50"
          disabled={folding}
          onclick={() => void foldNow()}
        >{folding ? 'Folding…' : 'Fold now'}</button>
      </div>
      {#if blocks.length === 0}
        <p class="mt-2 text-[12px] text-fg-4">No compressed blocks yet.</p>
      {:else}
        <p class="mt-1 text-[11px] text-fg-4">{count(totalSaved)} tokens saved by compression.</p>
        <ScrollArea type="auto" class="relative mt-2 overflow-hidden">
          <ScrollAreaViewport
            role="region"
            aria-label="Compressed blocks"
            class="max-h-[220px] w-full overflow-x-hidden overflow-y-auto overscroll-contain pr-1"
          >
            <ScrollAreaContent class="min-w-full">
              <ul class="flex flex-col gap-1.5">
                {#each blocks as block (block.blockId)}
                  <li class="flex items-center gap-2 rounded-xl border border-white/[0.08] bg-surface-well px-2.5 py-2">
                    <div class="min-w-0 flex-1">
                      <p class="truncate text-[12px] text-fg-2">{block.topic || block.summary || block.blockId}</p>
                      <p class="font-mono text-[10px] text-fg-4">
                        {block.blockId} · {block.turnCount} turns · {count(block.origTokens)} → {count(block.summaryTokens)}
                      </p>
                    </div>
                    <button
                      type="button"
                      class="ui-press inline-flex shrink-0 items-center gap-1 rounded-lg border border-white/[0.1] bg-surface-2 px-2 py-1 text-[11px] text-fg-2 hover:text-fg-1 disabled:opacity-50"
                      disabled={blocksBusy || block.restored}
                      onclick={() => void restore(block)}
                    ><RotateCcw class="size-3" />{block.restored ? 'Restored' : 'Restore'}</button>
                  </li>
                {/each}
              </ul>
            </ScrollAreaContent>
          </ScrollAreaViewport>
          <ScrollAreaScrollbar
            orientation="vertical"
            class="pointer-events-auto absolute top-1 right-1 bottom-1 z-10 flex w-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
          >
            <ScrollAreaThumb class="relative flex-1 rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]" />
          </ScrollAreaScrollbar>
        </ScrollArea>
      {/if}
      {#if foldNote}
        <p class="mt-2 rounded-lg border border-status-needs/30 bg-status-needs/8 px-2.5 py-1.5 text-[11.5px] text-status-needs" role="status">{foldNote}</p>
      {/if}
    </div>
  {/if}

  {#if breakdown}
    <div class="rounded-2xl border border-white/[0.08] bg-surface-card p-3">
      <div>
        <h3 class="text-[13px] font-semibold">What is in context</h3>
        <p class="mt-1 text-[12px] text-fg-3">Estimated from the latest outgoing proxy request, after compression. Not an exact allocation of the provider total.</p>
      </div>
      <div class="mt-3 flex h-2 overflow-hidden rounded bg-surface-3" role="img" data-testid="context-bar"
        aria-label={`Context estimate by category, ${count(breakdown.estimatedTokens)} tokens`}>
        {#each categories as [key, label, color] (key)}
          {@const value = breakdown[key]}
          <span
            style:background={color}
            style:width={`${breakdown.estimatedTokens ? value / breakdown.estimatedTokens * 100 : 0}%`}
            style:min-width={value > 0 ? '3px' : '0'}
            title={`${label}: ≈ ${count(value)}`}
          ></span>
        {/each}
      </div>
      <dl class="mt-3 flex flex-col gap-2.5 text-[13px]">
        {#each categories as [key, label, color] (key)}
          <div class="flex flex-col gap-1">
            <div class="flex items-center justify-between gap-3">
              <dt class="flex items-center gap-2 text-fg-2"><span class="size-2 rounded-full" style:background={color}></span>{label}</dt>
              <dd class="tabular-nums">≈ {count(breakdown[key])} <span class="text-fg-3">· {share(key)}</span></dd>
            </div>
            <Meter value={breakdown[key]} min={0} max={breakdown.estimatedTokens || 1} aria-label={`${label} share`} class="block">
              <MeterTrack class="h-1 overflow-hidden rounded-full bg-surface-3">
                <MeterIndicator class="h-full rounded-full" style="background:{color}" />
              </MeterTrack>
            </Meter>
          </div>
        {/each}
        <div class="flex justify-between border-t border-border pt-2.5"><dt>Total</dt><dd class="font-semibold tabular-nums">≈ {count(breakdown.estimatedTokens)}</dd></div>
      </dl>
      {#if breakdown.imageCount}
        <p class="mt-3 text-[12px] text-fg-3">{breakdown.imageCount} image(s) in context. Image token cost is not available; image bytes are excluded from the text estimate.</p>
      {/if}
      <p class="mt-2 text-[11px] text-fg-3">Text estimates use UTF-8 bytes ÷ 4. Provider tokenizers, message framing and hidden overhead differ. Compression counts retained summaries, not the original folded text.</p>
    </div>
  {:else if used !== null}
    <p class="rounded-2xl border border-dashed border-white/10 p-4 text-[13px] text-fg-3">Not available for this harness: the proxy never sees its requests, so there is no request body to break down.</p>
  {:else}
    <p class="rounded-2xl border border-dashed border-white/10 p-4 text-[13px] text-fg-3">Send a prompt to inspect the next request’s context breakdown.</p>
  {/if}
</div>

