<script lang="ts">
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import type { SubagentReport, SteerRoute } from '$lib/api/types';
  import { renderMarkdown } from '$lib/markdown';
  import { arrive, openuiReveal } from '$lib/motion';
  import { sessionPath } from '$lib/route';
  import { stripNotifyBlocks } from '$lib/openui/parser';

  let {
    report,
    route,
    projectId,
    grouped = false
  }: {
    report: SubagentReport;
    route?: SteerRoute;
    projectId: string;
    grouped?: boolean;
  } = $props();
  let reportOpen = $state(false);
  const failed = $derived(report.status === 'error' || report.status === 'stopped');
  const ROLE_LABELS: Record<string, string> = {
    spec: 'Spec reviewer',
    standards: 'Standards reviewer',
    design: 'Design reviewer',
    worker: 'Worker',
    scout: 'Scout',
    goldfish: 'Goldfish'
  };
  const roleLabel = $derived(ROLE_LABELS[report.role] ?? report.role);
  const summary = $derived(stripNotifyBlocks(report.summary ?? ''));
  const reportText = $derived(report.report ? stripNotifyBlocks(report.report) : '');
</script>

<section
  aria-label={failed ? 'Sub-agent error' : 'Sub-agent report'}
  data-grouped={grouped ? 'true' : undefined}
  in:arrive
  class="{grouped ? 'my-0.5' : 'my-1.5'} min-w-0 rounded-2xl border bg-surface-report px-4 py-3 text-[13px] shadow-[inset_0_1px_0_rgba(255,255,255,0.03)] {failed
    ? 'border-status-failed/60'
    : 'border-status-done/25'}"
>
  <div class="flex min-w-0 items-center gap-2">
    <span
      class="size-2 shrink-0 rounded-full {failed ? 'bg-status-failed' : 'bg-status-done'}"
      aria-hidden="true"
    ></span>
    <span class="shrink-0 text-[12px] font-medium text-fg-2">Subagent ·</span>
    <a
      class="min-w-0 truncate font-medium text-accent-local-strong underline decoration-white/20 underline-offset-2 hover:decoration-accent-local-strong"
      href={sessionPath(projectId, report.sessionId)}
    >
      {roleLabel}
    </a>
    <span class="chip shrink-0 status-pill" data-status={report.status}>{report.status}</span>
    <span class="ml-auto shrink-0 text-[11px] text-fg-3">{route === 'pending' ? 'Queued' : 'Delivered'}</span>
  </div>
  <div class="mt-1.5 flex min-w-0 items-center gap-2 text-[11px] text-fg-3">
    <span class="shrink-0 {failed ? 'font-medium text-failed-fg' : ''}">{failed ? 'Sub-agent error' : 'Sub-agent report'}</span>
    {#if report.ticketPath}
      <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-fg-3" title={report.ticketPath}>{report.ticketPath}</span>
    {/if}
  </div>
  {#if summary}
    <p class="mt-2 break-words text-[12.5px] leading-relaxed text-fg-2 {reportOpen ? '' : 'line-clamp-2'}">{summary}</p>
  {/if}
  {#if reportText}
    <Collapsible bind:open={reportOpen} class="mt-2.5 border-t border-white/[0.06] pt-2">
      <div class="flex min-w-0 items-center justify-between gap-2">
        <span class="min-w-0 flex-1 truncate text-[11px] text-fg-3">{report.sessionId}</span>
        <CollapsibleTrigger
          class="group flex shrink-0 items-center gap-1 text-[11px] text-fg-3 select-none hover:text-fg-2 ui-focus-ring rounded-full"
        >
          Full report
          <ChevronDown class="size-3.5 transition-transform duration-150 group-data-[open]:rotate-180" />
        </CollapsibleTrigger>
      </div>
      <CollapsiblePanel>
        <div class="md mt-2 min-w-0 rounded-xl border border-border/70 bg-surface-1/90 p-3" in:openuiReveal>{@html renderMarkdown(reportText)}</div>
      </CollapsiblePanel>
    </Collapsible>
  {/if}
</section>
