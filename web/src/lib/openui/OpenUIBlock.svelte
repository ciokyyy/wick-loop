<script lang="ts">
  import { setContext } from 'svelte';
  import { Renderer, type Library, type OpenUIError, type ParseResult } from '@openuidev/svelte-lang';
  import { openuiReveal } from '$lib/motion';
  import { OPENUI_ACTION, type OpenUIAction } from './ActionBar.svelte';
  import { GRILL_REPLY } from './grill';
  import { openuiLibrary, parseOpenUI } from './library';

  let {
    source,
    closed = true,
    onaction = null,
    reply = null,
    library = openuiLibrary,
    parse = parseOpenUI
  }: {
    source: string;
    closed?: boolean;
    onaction?: OpenUIAction | null;
    reply?: string | null;
    library?: Library;
    parse?: (source: string) => ParseResult;
  } = $props();
  setContext(OPENUI_ACTION, (prompt: string): ReturnType<OpenUIAction> => {
    if (typeof prompt !== 'string' || prompt.trim().length === 0) return;
    if (!onaction) return { ok: false, message: 'Actions are not connected here.' };
    return onaction(prompt);
  });
  setContext(GRILL_REPLY, () => reply);

  let renderErrors = $state<OpenUIError[]>([]);

  const parsed = $derived.by<{ result: ParseResult | null; failed: boolean }>(() => {
    try {
      return { result: parse(source), failed: false };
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
  const showRaw = $derived(closed && (!canRender || renderBlocked));
  const showShimmer = $derived(!closed && (!canRender || renderBlocked));

  function onRenderError(errors: OpenUIError[]) {
    renderErrors = errors;
  }
</script>

<div class="min-w-0" in:openuiReveal data-testid="openui-block">
  {#if showRaw}
    <pre
      class="max-h-80 min-w-0 overflow-x-auto overflow-y-auto rounded-xl border border-white/[0.08] bg-[#0D1018] p-3 font-mono text-[12px] leading-relaxed text-fg-2"
      data-testid="openui-raw"
      aria-label="Raw OpenUI source"
    ><code>{source}</code></pre>
  {:else if showShimmer}
    <div class="space-y-2.5" data-testid="openui-streaming" aria-label="Rendering OpenUI block">
      <div class="h-3 w-1/3 rounded-full skeleton-shimmer"></div>
      <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
        <div class="h-16 rounded-xl skeleton-shimmer"></div>
        <div class="hidden h-16 rounded-xl skeleton-shimmer sm:block"></div>
        <div class="hidden h-16 rounded-xl skeleton-shimmer sm:block"></div>
      </div>
      <span class="sr-only">Streaming OpenUI block…</span>
    </div>
  {:else}
    <Renderer response={source} library={library} isStreaming={!closed} onError={onRenderError} />
  {/if}
</div>
