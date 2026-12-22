<script lang="ts">
  import Button from '$lib/components/ui/button.svelte';

  let {
    text,
    retry,
    detail,
    progress,
    onretry
  }: {
    text?: string;
    retry?: 'retrying' | 'finished';
    detail?: string;
    progress?: string;
    onretry?: () => void;
  } = $props();
  const parsed = $derived(text?.match(/attempt (\d+)\/(\d+), waiting (\d+)s/));
  const status = $derived(progress || (parsed ? `${parsed[1]}/${parsed[2]} · ${parsed[3]}s` : ''));
  const message = $derived((detail ?? text ?? '').replace(/^stream was interrupted:\s*/i, '').trim());
  const showDetail = $derived(Boolean(detail) || /^stream was interrupted:/i.test(text ?? ''));

  function run() {
    if (onretry) onretry();
    else if (typeof window !== 'undefined') window.location.reload();
  }
</script>

<div
  class="my-2 min-w-0 rounded-xl border border-status-failed/25 bg-status-failed-soft px-2.5 py-2 text-[13px] shadow-[inset_0_1px_0_rgba(255,255,255,0.03)]"
  data-testid="retry-row"
  data-state={retry}
  role="status"
>
  <div class="flex min-w-0 items-center gap-2">
    <span class="flex h-4 w-4 shrink-0 items-center justify-center" aria-hidden="true">
      <span class="h-2 w-2 rounded-full bg-status-failed"></span>
    </span>
    <span class="min-w-0 flex-1 truncate font-display text-[12.5px] font-semibold text-failed-fg-soft"
      >Stream interrupted</span
    >
    {#if retry === 'finished'}
      <span
        class="inline-flex shrink-0 items-center gap-1 rounded-md bg-status-done/12 px-1.5 py-0.5 font-mono text-[10px] leading-4 font-medium text-status-done-fg tabular-nums"
      >
        <svg viewBox="0 0 24 24" class="h-2.5 w-2.5 fill-none stroke-current stroke-2" aria-hidden="true">
          <path d="m5 12 4 4L19 6" />
        </svg>
        Retried{status ? ` ${status}` : ''}
      </span>
    {:else if retry === 'retrying'}
      <span
        class="shrink-0 rounded-md bg-status-warn-strong/12 px-1.5 py-0.5 font-mono text-[10px] leading-4 font-medium text-status-warn-fg tabular-nums"
        >Retrying{status ? ` ${status}` : ''}</span
      >
      <Button variant="ghost" size="sm" onclick={run}>Retry</Button>
    {/if}
  </div>
  {#if showDetail && message}
    <div class="mt-1 pl-6 text-[11.5px] leading-[1.45] text-fg-2 [overflow-wrap:anywhere]">{message}</div>
  {/if}
</div>
