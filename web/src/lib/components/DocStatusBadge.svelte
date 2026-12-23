<script lang="ts">
  import { normalizeStatus } from '$lib/docs';

  let { status, resolution = null }: { status: string; resolution?: string | null } = $props();
  const normalized = $derived(normalizeStatus(status, resolution));
  const TONES: Record<string, string> = {
    open: 'border-status-paused/35 bg-status-paused/10 text-status-paused',
    'in-progress': 'border-status-needs/35 bg-status-needs/10 text-status-needs',
    blocked: 'border-status-failed/35 bg-status-failed/10 text-status-failed',
    done: 'border-status-done/35 bg-status-done/10 text-status-done'
  };
  const RESOLUTION_TONES: Record<string, string> = {
    fixed: 'border-status-done/35 bg-status-done/10 text-status-done',
    accepted: 'border-status-working/35 bg-status-working/10 text-status-working',
    parked: 'border-status-paused/35 bg-status-paused/10 text-status-paused'
  };
</script>

<span
  class="inline-flex shrink-0 items-center rounded-full border px-1.5 py-0.5 text-[10px] font-medium leading-none {TONES[normalized.status]}"
  data-testid="doc-status-badge"
  data-status={normalized.status}
>
  {normalized.status}
</span>
{#if normalized.resolution}
  <span
    class="inline-flex shrink-0 items-center rounded-full border px-1.5 py-0.5 text-[10px] font-medium leading-none {RESOLUTION_TONES[normalized.resolution]}"
    data-testid="doc-resolution-badge"
    data-resolution={normalized.resolution}
  >
    {normalized.resolution}
  </span>
{/if}
