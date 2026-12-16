<script lang="ts">
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import type { SubagentReport, SteerRoute } from '$lib/api/types';
  import { renderMarkdown } from '$lib/markdown';
  import { sessionPath } from '$lib/route';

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
</script>

<section
  aria-label={failed ? 'Sub-agent error' : 'Sub-agent report'}
  data-grouped={grouped ? 'true' : undefined}
  class="{grouped ? 'my-0.5' : 'my-1.5'} min-w-0 rounded-xl border bg-[#0F121B] px-3 py-2 text-[13px] {failed
    ? 'border-status-failed/60'
    : 'border-white/[0.08]'}"
>
  <div class="flex min-w-0 items-center gap-2">
    <a
      class="min-w-0 truncate font-medium text-[#FF9461] underline decoration-white/20 underline-offset-2 hover:decoration-[#FF9461]"
      href={sessionPath(projectId, report.sessionId)}
    >
      {roleLabel}
    </a>
    <span class="chip shrink-0 status-pill" data-status={report.status}>{report.status}</span>
    <span class="ml-auto shrink-0 text-[12px] text-fg-3">{route === 'pending' ? 'Queued' : 'Delivered'}</span>
  </div>
  <div class="mt-0.5 flex min-w-0 items-center gap-2 text-[12px] text-fg-3">
    <span class="shrink-0 {failed ? 'font-medium text-failed-fg' : ''}">{failed ? 'Sub-agent error' : 'Sub-agent report'}</span>
    {#if report.ticketPath}
      <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-3" title={report.ticketPath}>{report.ticketPath}</span>
    {/if}
  </div>
  {#if report.summary}
    <p class="mt-1 break-words text-fg-2 {reportOpen ? '' : 'line-clamp-2'}">{report.summary}</p>
  {/if}
  {#if report.report}
    <Collapsible bind:open={reportOpen} class="mt-1">
      <CollapsibleTrigger
        class="group flex items-center gap-1 text-[12px] text-fg-3 select-none hover:text-fg-2"
      >
        Full report
        <ChevronDown class="size-3.5 transition-transform duration-150 group-data-[open]:rotate-180" />
      </CollapsibleTrigger>
      <CollapsiblePanel>
        <div class="md mt-1.5 min-w-0">{@html renderMarkdown(report.report)}</div>
      </CollapsiblePanel>
    </Collapsible>
  {/if}
</section>
