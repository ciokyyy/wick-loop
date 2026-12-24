<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import X from '@lucide/svelte/icons/x';
  import type { SubagentReport } from '$lib/api/types';
  import type { FeedItem } from '$lib/feed';
  import { renderMarkdown } from '$lib/markdown';
  import { arrive, openuiReveal } from '$lib/motion';
  import { sessionPath } from '$lib/route';
  import { stripNotifyBlocks } from '$lib/openui/parser';

  let {
    items,
    batch,
    report,
    route,
    projectId = '',
    grouped = false
  }: {
    items?: FeedItem[];
    batch?: string;
    report?: SubagentReport;
    route?: string;
    projectId?: string | null;
    grouped?: boolean;
  } = $props();

  type Entry = {
    key: string;
    report: SubagentReport;
    route?: string;
    summary: string;
    body: string;
    hasDetails: boolean;
  };

  function makeEntry(key: string, report: SubagentReport, route?: string): Entry {
    const summary = stripNotifyBlocks(report.summary ?? '');
    const body = report.report ? stripNotifyBlocks(report.report) : '';
    return { key, report, route, summary, body, hasDetails: !!(summary || body || report.ticketPath) };
  }

  const entries: Entry[] = $derived.by(() => {
    const list = items ?? [];
    if (list.length > 0) {
      return list.flatMap((it) => (it.report ? [makeEntry(it.id, it.report, it.route)] : []));
    }
    return report ? [makeEntry(report.sessionId, report, route)] : [];
  });
  const doneCount = $derived(entries.filter((e) => e.report.status === 'done').length);
  const failedCount = $derived(entries.filter((e) => isFailed(e.report.status)).length);
  const cardFailed = $derived(failedCount > 0);
  let openKeys = $state<Record<string, boolean>>({});
  function isFailed(status: string) {
    return status !== 'done';
  }
  function titleOf(report: SubagentReport) {
    return (report.title ?? '').trim() || 'Subagent';
  }
  function showQueued(value?: string) {
    return !!value && value !== 'idle' && value !== 'injected';
  }
  function toggle(key: string) {
    openKeys = { ...openKeys, [key]: !openKeys[key] };
  }
</script>

<section
  aria-label={batch ? 'Batch report' : 'Report card'}
  data-grouped={grouped ? 'true' : undefined}
  in:arrive
  class="{grouped ? 'my-0.5' : 'my-1.5'} min-w-0 overflow-hidden rounded-xl border bg-surface-report text-[12.5px] shadow-[inset_0_1px_0_rgba(255,255,255,0.03)] {cardFailed
    ? 'border-status-failed/60'
    : 'border-status-done/25'}"
>
  {#if batch}
    <div class="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 border-b border-white/[0.06] bg-surface-1/40 px-3 py-1.5 text-[11px]">
      <span class="font-medium text-fg-2">Batch {batch} · {doneCount}/{entries.length} done</span>
      {#if failedCount > 0}
        <span class="text-status-failed">· {failedCount} failed</span>
      {/if}
    </div>
  {/if}
  <ul class="divide-y divide-white/[0.05]">
    {#each entries as entry (entry.key)}
      <li class="min-w-0">
        <div class="flex min-w-0 items-center gap-2 px-3 py-1.5">
          <span class="grid size-4 shrink-0 place-items-center" aria-hidden="true">
            {#if entry.report.status === 'done'}
              <Check class="size-3 text-status-done" />
            {:else if isFailed(entry.report.status)}
              <X class="size-3 text-status-failed" />
            {:else}
              <span class="size-1.5 rounded-full bg-fg-3"></span>
            {/if}
          </span>
          <a
            class="min-w-0 flex-1 truncate text-[12.5px] font-medium text-fg-1 underline decoration-white/15 underline-offset-2 hover:text-accent-local-strong hover:decoration-accent-local-strong"
            href={sessionPath(projectId ?? '', entry.report.sessionId)}
          >
            {titleOf(entry.report)}
          </a>
          <span class="chip inline-flex w-[70px] shrink-0 items-center justify-center lowercase" data-role={entry.report.role}>
            {entry.report.role}
          </span>
          {#if showQueued(entry.route)}
            <span class="chip shrink-0 text-status-needs">Queued</span>
          {/if}
          {#if entry.hasDetails}
            <button
              type="button"
              aria-expanded={openKeys[entry.key] ? 'true' : 'false'}
              onclick={() => toggle(entry.key)}
              class="ui-focus-ring flex shrink-0 items-center gap-0.5 rounded-md px-1.5 py-1 text-[11px] text-fg-3 select-none hover:bg-surface-2 hover:text-fg-2"
            >
              Full report
              <ChevronDown class="size-3.5 transition-transform duration-[var(--dur-fast)] {openKeys[entry.key] ? 'rotate-180' : ''}" />
            </button>
          {/if}
        </div>
        {#if openKeys[entry.key] && entry.hasDetails}
          <div class="border-t border-white/[0.05] bg-surface-1/30 px-3 py-2" in:openuiReveal>
            {#if entry.summary}
              <p class="break-words text-[12px] leading-relaxed text-fg-2">{entry.summary}</p>
            {/if}
            {#if entry.report.ticketPath}
              <div class="mt-1 truncate font-mono text-[11px] text-fg-3" title={entry.report.ticketPath}>{entry.report.ticketPath}</div>
            {/if}
            {#if entry.body}
              <div class="md mt-1.5 min-w-0 rounded-lg border border-border/70 bg-surface-1/90 p-2.5">{@html renderMarkdown(entry.body)}</div>
            {/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
</section>
