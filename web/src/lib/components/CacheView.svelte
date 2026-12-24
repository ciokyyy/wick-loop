<script lang="ts">
  import { api } from '$lib/api';
  import type { SessionBlocks, SessionStatus, UsageRecord } from '$lib/api/types';
  import { coldStart, latestHit, percentLabel, sessionHit, trendPoints } from '$lib/cache';
  import CacheTrend from './CacheTrend.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import Database from '@lucide/svelte/icons/database';
  import Boxes from '@lucide/svelte/icons/boxes';
  import EmptyState from './EmptyState.svelte';
  import * as Table from './ui/table';
  const RECENT = 10;
  const HISTORY = 200;

  let { sessionId, status = 'idle' }: { sessionId: string; status?: SessionStatus } = $props();

  let rows = $state<UsageRecord[] | null>(null);
  let blocks = $state<SessionBlocks | null>(null);
  let failure = $state('');
  let shownFor = '';

  $effect(() => {
    const id = sessionId;
    void status;
    let current = true;
    if (id !== shownFor) rows = null;
    shownFor = id;
    failure = '';
    void api.sessionBlocks(id).then((loaded) => { if (current) blocks = loaded; }).catch(() => { if (current) blocks = null; });
    api
      .sessionUsage(id, HISTORY)
      .then((loaded) => {
        if (current) rows = loaded;
      })
      .catch((cause: unknown) => {
        if (current) failure = cause instanceof Error ? cause.message : String(cause);
      });
    return () => {
      current = false;
    };
  });

  const loaded = $derived(rows ?? []);
  const reported = $derived(loaded.some((row) => row.hitPercent !== null));
  const latest = $derived(latestHit(loaded));
  const session = $derived(sessionHit(loaded));
  const points = $derived(trendPoints(loaded));
  const recent = $derived(loaded.slice(-RECENT).reverse());
  const count = (value: number) => value.toLocaleString('en-US');
  const priced = $derived(loaded.some((row) => typeof row.savedUsd === 'number'));
  const savedUsd = $derived(loaded.reduce((sum, row) => sum + (row.savedUsd ?? 0), 0));
</script>

<div class="min-h-0 flex-1 overflow-y-auto px-4 py-4">
<div class="mx-auto flex max-w-[760px] flex-col gap-4">
<h2 class="text-[17px] font-semibold tracking-[-0.01em]">Prompt cache</h2>
{#if failure}
  <div class="rounded-xl border border-status-failed/40 bg-status-failed/10 p-4 text-[13px] text-failed-fg shadow-card" role="alert">{failure}</div>
{:else if rows === null}
  <div class="grid flex-1 place-items-center rounded-2xl border border-white/[0.08] bg-surface-1/70 p-8 text-[13px] text-fg-3" role="status" aria-label="Loading prompt cache">
    <div class="flex items-center gap-2">
      <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
      <span class="live-shimmer inline-block rounded-lg px-2 py-1">Loading…</span>
    </div>
  </div>
{:else if loaded.length === 0}
  <EmptyState icon={Database} title="No model requests yet." description="Each request's prompt-cache counts appear here once the provider answers." />
{:else if !reported}
  <EmptyState icon={Database} title="Cache fields unavailable" description="The provider reports no cache fields for this Session, so no hit rate is shown. Caching may be unsupported, or the prompts are below the provider's minimum prompt size for caching." />
{:else}
  <div class="flex flex-col gap-5">
    <section class="grid grid-cols-2 gap-3 sm:grid-cols-3" aria-label="Prompt-cache hit rate">
      <div class="rounded-2xl border border-white/[0.08] bg-surface-1 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
        <p class="text-[12px] text-fg-4">Latest request</p>
        <p class="mt-1 text-[30px] leading-tight font-semibold tracking-tight text-status-done tabular-nums" data-testid="latest-hit">{percentLabel(latest)}</p>
      </div>
      <div class="rounded-2xl border border-white/[0.08] bg-surface-1 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
        <p class="text-[12px] text-fg-4">Session, token-weighted</p>
        <p class="mt-1 text-[30px] leading-tight font-semibold tracking-tight text-status-done tabular-nums" data-testid="session-hit">{percentLabel(session)}</p>
        <p class="mt-1 text-[12px] text-fg-4">
          {loaded.length >= HISTORY ? `Across the last ${HISTORY} requests` : `Across ${loaded.length} requests`}
        </p>
      </div>
      <div class="col-span-2 rounded-2xl border border-white/[0.08] bg-surface-1 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:col-span-1">
        <p class="text-[12px] text-fg-4">Saved with cache</p>
        <p class="mt-1 text-[30px] leading-tight font-semibold tracking-tight text-accent-local-fg tabular-nums" data-testid="cache-saved">{priced ? `$${savedUsd.toFixed(2)}` : '—'}</p>
        <p class="mt-1 text-[12px] text-fg-4">{priced ? 'Provider-reported savings' : 'No priced requests yet'}</p>
      </div>
    </section>

    {#if coldStart(loaded)}
      <p class="text-[12px] text-fg-3">
        The oldest request shown wrote the cache without reading it, so the early points start low.
      </p>
    {/if}

    <section class="rounded-2xl border border-white/[0.08] bg-surface-1 p-3 shadow-card" aria-label="Hit rate per request">
      <CacheTrend {points} />
    </section>

    <section class="flex flex-col gap-2" aria-label="Recent requests">
      <h3 class="font-display text-[13px] font-semibold">Last {recent.length} requests, newest first</h3>
      <ScrollList label="Recent requests" maxHeight="max-h-[260px]">
        <Table.Root>
          <Table.Header>
            <Table.Row>
              <Table.Head>Request</Table.Head>
              <Table.Head class="text-right">Cached</Table.Head>
              <Table.Head class="text-right">Written</Table.Head>
              <Table.Head class="text-right">Fresh</Table.Head>
              <Table.Head class="text-right">Hit</Table.Head>
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {#each recent as row (row.seq)}
              <Table.Row>
                <Table.Cell>
                  #{row.seq}
                  {#if row.fold}
                    <span
                      class="ml-2 rounded border border-border px-1 text-[10px] text-fg-3"
                      data-testid="fold-badge"
                      title="A compression rewrote the head of the conversation before this request, so the provider cache restarted."
                    >fold</span>
                  {/if}
                </Table.Cell>
                <Table.Cell class="text-right tabular-nums">{count(row.cachedTokens)}</Table.Cell>
                <Table.Cell class="text-right tabular-nums">{count(row.cacheCreationTokens)}</Table.Cell>
                <Table.Cell class="text-right tabular-nums">{count(row.freshInputTokens)}</Table.Cell>
                <Table.Cell class="text-right tabular-nums">{percentLabel(row.hitPercent ?? null)}</Table.Cell>
              </Table.Row>
            {/each}
          </Table.Body>
        </Table.Root>
      </ScrollList>
      <p class="text-[11px] text-fg-4">Tokens. Written: the provider wrote this part of the prompt to its cache. Fresh: the rest of the prompt, neither read nor written. fold: a compression rewrote the head of the conversation before this request, so the provider cache restarted from the first turn and this request paid full price.</p>
    </section>
    <section class="flex flex-col gap-2" aria-label="Compressed blocks">
      <h3 class="font-display text-[13px] font-semibold">Compressed blocks</h3>
      {#if blocks && blocks.blocks.length > 0}
        <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-surface-1">
          <ScrollList label="Compressed blocks" maxHeight="max-h-[220px]">
            {#each blocks.blocks as block (block.blockId)}
              <div class="flex min-w-0 items-start gap-3 border-b border-white/[0.06] px-3 py-2.5 last:border-0">
                <span class="mt-0.5 shrink-0 rounded-md border border-brand/25 bg-brand/10 px-1.5 py-0.5 font-mono text-[10px] text-accent-local-fg">−{block.savedTokens}</span>
                <div class="min-w-0 flex-1">
                  <p class="truncate text-[12.5px] font-medium text-fg-1">{block.topic || block.blockId}</p>
                  <p class="line-clamp-2 text-[11.5px] text-fg-4">{block.summary}</p>
                </div>
                <span class="shrink-0 font-mono text-[10px] text-fg-4">{block.origTokens}→{block.summaryTokens}</span>
              </div>
            {/each}
          </ScrollList>
          <div class="border-t border-white/[0.07] px-3 py-2 font-mono text-[10.5px] text-fg-4">Total saved {blocks.totalSavedTokens.toLocaleString('en-US')} tokens</div>
        </div>
      {:else}
<EmptyState icon={Boxes} title="No compressed blocks in this Session yet." description="Compressed history appears here after the proxy folds turns." />
      {/if}
    </section>
  </div>
{/if}
</div>
</div>
