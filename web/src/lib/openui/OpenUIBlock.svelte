<script lang="ts">
  import { setContext } from 'svelte';
  import { Renderer, type OpenUIError, type ParseResult } from '@openuidev/svelte-lang';
  import { openuiReveal } from '$lib/motion';
  import { toast } from '@ui-sdk/svelte/toast';
  import Copy from '@lucide/svelte/icons/copy';
  import { OPENUI_ACTION } from './ActionBar.svelte';
  import { openuiLibrary, parseOpenUI } from './library';

  let {
    source,
    closed = true,
    onaction = null
  }: {
    source: string;
    closed?: boolean;
    onaction?: ((prompt: string) => void | Promise<void>) | null;
  } = $props();

  setContext(OPENUI_ACTION, (prompt: string) => {
    if (typeof prompt !== 'string' || prompt.trim().length === 0) return;
    return onaction?.(prompt);
  });

  let view = $state<'rendered' | 'raw'>('rendered');
  let renderErrors = $state<OpenUIError[]>([]);

  const parsed = $derived.by<{ result: ParseResult | null; failed: boolean }>(() => {
    try {
      return { result: parseOpenUI(source), failed: false };
    } catch {
      return { result: null, failed: true };
    }
  });

  const root = $derived(parsed.result?.root ?? null);
  const parseErrors = $derived(parsed.result?.meta.errors ?? []);
  const blockingErrors = $derived(parseErrors.filter((error) => error.severity !== 'warning'));
  const canRender = $derived.by(() => {
    if (parsed.failed || !root) return false;
    if (!closed) return true;
    return !parsed.result?.meta.incomplete && blockingErrors.length === 0;
  });
  const renderBlocked = $derived(renderErrors.some((error) => error.severity !== 'warning'));
  const showRaw = $derived(view === 'raw' || (closed && (!canRender || renderBlocked)));
  const showShimmer = $derived(!closed && !showRaw && (!canRender || renderBlocked));

  async function copyRaw() {
    try {
      await navigator.clipboard?.writeText(source);
      toast.success('Copied');
    } catch {
      toast.error('Could not copy');
    }
  }

  function onRenderError(errors: OpenUIError[]) {
    renderErrors = errors;
  }
</script>

<div
  class="min-w-0 overflow-hidden rounded-2xl border border-white/[0.10] bg-[#11141E] shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]"
  in:openuiReveal
  data-testid="openui-block"
>
  <div class="h-8 px-3 border-b border-border/70 bg-surface-2/60 flex items-center justify-between">
    <div class="flex min-w-0 items-center gap-2">
      <span class="size-1.5 shrink-0 rounded-full bg-brand" aria-hidden="true"></span>
      <span class="shrink-0 font-mono text-[10px] font-medium tracking-[0.12em] text-fg-3">OPENUI</span>
      {#if !closed}
        <span class="shrink-0 text-[10px] text-fg-3">streaming</span>
      {:else if canRender && !renderBlocked}
        <span class="shrink-0 rounded-full border border-status-done/25 bg-status-done/10 px-1.5 py-0.5 text-[10px] font-medium text-status-done">Ready</span>
      {/if}
    </div>
    <div class="flex shrink-0 items-center gap-1.5">
      <div class="inline-flex overflow-hidden rounded-md border border-border/80 bg-surface-1/70 p-0.5">
        <button
          type="button"
          class="min-h-7 rounded px-2 text-[11px] transition-colors ui-focus-ring {view === 'rendered'
            ? 'bg-surface-3 text-fg-1'
            : 'text-fg-3 hover:text-fg-1'} {!canRender && closed ? 'cursor-default opacity-60' : ''}"
          aria-pressed={view === 'rendered'}
          disabled={!canRender && closed}
          onclick={() => (view = 'rendered')}
        >Rendered</button>
        <button
          type="button"
          class="min-h-7 rounded px-2 text-[11px] transition-colors ui-focus-ring {view === 'raw'
            ? 'bg-surface-3 text-fg-1'
            : 'text-fg-3 hover:text-fg-1'}"
          aria-pressed={view === 'raw'}
          onclick={() => (view = 'raw')}
        >Raw</button>
      </div>
      <button
        type="button"
        class="ui-press ui-focus-ring inline-flex min-h-7 items-center gap-1 rounded-md px-2 text-[11px] text-fg-3 transition-colors hover:bg-surface-3 hover:text-fg-1"
        aria-label="Copy raw"
        onclick={() => void copyRaw()}
      >
        <Copy class="size-3.5" />
        <span class="max-sm:hidden">Copy raw</span>
      </button>
    </div>
  </div>

  {#if showRaw}
    <div data-testid="openui-raw">
      <div class="flex items-center justify-between gap-2 border-b border-border/60 bg-surface-1/50 px-3 py-1.5">
        <span class="font-mono text-[10px] tracking-[0.08em] text-fg-3 uppercase">Raw view</span>
        {#if closed && !canRender}
          <span class="text-[11px] text-fg-3">Could not render structured block</span>
        {/if}
      </div>
      <pre class="max-h-80 overflow-x-auto overflow-y-auto p-3 font-mono text-[12px] leading-relaxed text-fg-2"><code>{source}</code></pre>
    </div>
  {:else if showShimmer}
    <div class="space-y-2.5 p-4" data-testid="openui-streaming" aria-label="Rendering OpenUI block">
      <div class="h-3 w-1/3 rounded-full skeleton-shimmer"></div>
      <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
        <div class="h-16 rounded-xl skeleton-shimmer"></div>
        <div class="hidden h-16 rounded-xl skeleton-shimmer sm:block"></div>
        <div class="hidden h-16 rounded-xl skeleton-shimmer sm:block"></div>
      </div>
      <span class="sr-only">Streaming OpenUI block…</span>
    </div>
  {:else}
    <div class="min-w-0 p-4">
      <Renderer response={source} library={openuiLibrary} isStreaming={!closed} onError={onRenderError} />
    </div>
  {/if}
</div>
