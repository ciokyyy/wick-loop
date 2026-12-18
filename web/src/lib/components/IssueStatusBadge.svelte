<script lang="ts">
  import { statusTone } from '$lib/issues';

  let { status }: { status: string } = $props();
  const normalized = $derived(statusTone(status));
  const TONES: Record<string, string> = {
    open: 'border-status-paused/35 bg-status-paused/10 text-status-paused',
    'waiting-approval': 'border-status-needs/35 bg-status-needs/10 text-status-needs',
    accepted: 'border-status-working/35 bg-status-working/10 text-status-working',
    fixed: 'border-status-done/35 bg-status-done/10 text-status-done'
  };
</script>

<span
  class="inline-flex shrink-0 items-center rounded-full border px-1.5 py-0.5 text-[10px] font-medium leading-none {TONES[normalized]}"
  data-testid="issue-status-badge"
  data-status={normalized}
>
  {normalized}
</span>
