<script lang="ts">
  import Button from '$lib/components/ui/button.svelte';

  let {
    text,
    retry,
    onretry
  }: { text?: string; retry?: 'retrying' | 'finished'; onretry?: () => void } = $props();
  const countdown = $derived(text?.match(/waiting (\d+)s/)?.[1] ?? '');

  function run() {
    if (onretry) onretry();
    else if (typeof window !== 'undefined') window.location.reload();
  }
</script>

<div
  class="my-2 flex min-w-0 items-center gap-2.5 rounded-xl border px-3 py-2 text-[13px] {retry === 'retrying'
    ? 'border-status-warn/30 bg-status-warn/8 text-fg-2'
    : 'border-border bg-surface-1 text-fg-3'}"
  data-testid="retry-row"
  data-state={retry}
  role="status"
>
  <span
    class="h-1.5 w-1.5 shrink-0 rounded-full {retry === 'retrying' ? 'bg-status-failed' : 'bg-fg-4'}"
    aria-hidden="true"
  ></span>
  <span class="min-w-0 flex-1 truncate">{text}</span>
  {#if retry === 'retrying'}
    {#if countdown}
      <span class="shrink-0 font-mono text-[12px] text-status-warn tabular-nums">{countdown}s</span>
    {/if}
    <Button variant="ghost" size="sm" onclick={run}>Retry</Button>
  {/if}
</div>
