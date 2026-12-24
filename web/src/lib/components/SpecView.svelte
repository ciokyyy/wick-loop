<script lang="ts">
  import { api } from '$lib/api';
  import { normalizeStatus } from '$lib/docs';
  import type { BuildDetail } from '$lib/api/types';
  import ScrollList from './ui/scroll-list.svelte';
  import FileText from '@lucide/svelte/icons/file-text';
  import EmptyState from './EmptyState.svelte';
  import * as Table from './ui/table';

  let { sessionId }: { sessionId: string } = $props();

  function statusLabel(status: string, resolution?: string | null): string {
    const normalized = normalizeStatus(status, resolution);
    return normalized.resolution ? `${normalized.status} (${normalized.resolution})` : normalized.status;
  }

  let detail = $state<BuildDetail | null>(null);
  let failure = $state('');
  let missing = $state(false);

  $effect(() => {
    const id = sessionId;
    let current = true;
    failure = '';
    api
      .sessionBuild(id)
      .then((loaded) => {
        if (!current) return;
        detail = loaded;
        missing = false;
      })
      .catch((cause: unknown) => {
        if (!current) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        if (message === '404' || message.startsWith('404 ')) {
          detail = null;
          missing = true;
        } else {
          failure = message;
          missing = false;
        }
      });
    return () => {
      current = false;
    };
  });

  const banners: Record<BuildDetail['state'], string> = {
    live: '',
    ended: 'Build ended',
    complete: 'All tickets done or parked',
    superseded: 'Another Session builds this spec',
    unreadable: 'Spec files unreadable',
    quiet: ''
  };
  const banner = $derived(
    detail
      ? detail.state === 'quiet'
        ? `No activity for ${Math.floor(detail.ageMs / 60_000)} min`
        : banners[detail.state]
      : ''
  );
  const parked = $derived(detail?.tickets.filter((ticket) => ticket.parked) ?? []);
</script>

<div class="min-h-0 flex-1 overflow-y-auto px-4 py-4">
<div class="mx-auto flex max-w-[760px] flex-col gap-4">
<h2 class="font-display text-[17px] font-semibold tracking-[-0.01em]">{detail ? `Spec ${detail.spec}` : 'Spec'}</h2>
{#if failure}
  <div class="rounded-xl border border-status-failed/40 bg-status-failed/10 p-4 text-[13px] text-failed-fg shadow-card" role="alert">{failure}</div>
{/if}
{#if banner}
  <p class="rounded-2xl border border-white/[0.08] bg-surface-1 p-4 text-[13px] text-fg-2 shadow-card" role="status">{banner}</p>
{:else if missing}
  <EmptyState icon={FileText} title="No build linked" description="Link a build to this Session to see spec progress." />
{:else if detail === null && !failure}
  <div class="grid flex-1 place-items-center rounded-xl border border-border/80 bg-surface-1/60 p-8 text-[13px] text-fg-3" role="status" aria-label="Loading spec">
    <div class="flex items-center gap-2">
      <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
      <span class="live-shimmer inline-block rounded-lg px-2 py-1">Loading…</span>
    </div>
  </div>
{/if}
{#if detail}
  {#if detail.tickets.length > 0}
    <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-surface-1 shadow-card">
      <ScrollList label="Tickets" maxHeight="max-h-[260px]">
        <Table.Root class="text-[13px]">
          <Table.Header>
            <Table.Row class="border-border/70 bg-surface-0/60 text-[12px] text-fg-3">
              <Table.Head>Number</Table.Head>
              <Table.Head>Status</Table.Head>
              <Table.Head>Blockers</Table.Head>
              <Table.Head>Title</Table.Head>
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {#each detail.tickets as ticket (ticket.number)}
              <Table.Row class="border-border/60 hover:bg-surface-2/50">
                <Table.Cell class="font-mono tabular-nums text-fg-2">{ticket.number}</Table.Cell>
                <Table.Cell class="text-fg-2">{statusLabel(ticket.status, ticket.resolution)}</Table.Cell>
                <Table.Cell class="font-mono tabular-nums text-fg-2">{ticket.blockedBy.join(', ') || '–'}</Table.Cell>
                <Table.Cell class="whitespace-normal text-fg-1">{ticket.title}</Table.Cell>
              </Table.Row>
            {/each}
          </Table.Body>
        </Table.Root>
      </ScrollList>
    </div>
  {/if}
  {#if parked.length > 0}
    <section class="flex flex-col gap-2">
      <h3 class="text-[13px] font-semibold">Parked questions</h3>
      <ScrollList label="Parked questions" maxHeight="max-h-[200px]">
        <div class="flex flex-col gap-2">
          {#each parked as ticket (ticket.number)}
            <p class="rounded-2xl border border-status-needs/35 bg-surface-1 p-4 text-[13px] text-fg-2 shadow-card">
              <span class="font-mono text-status-needs">{ticket.number}</span>
              {ticket.parked}
            </p>
          {/each}
        </div>
      </ScrollList>
    </section>
  {/if}
  {#if detail.logTail}
    <section class="flex flex-col gap-2">
      <h3 class="text-[13px] font-semibold">Build log</h3>
      <ScrollList label="Build log" maxHeight="max-h-[240px]">
        <pre class="overflow-x-auto rounded-xl border border-code-border bg-code-bg p-4 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-fg-2 shadow-[inset_0_1px_3px_rgb(0_0_0/0.35)]" data-testid="log-tail">{detail.logTail}</pre>
      </ScrollList>
    </section>
  {/if}
{/if}
</div>
</div>
