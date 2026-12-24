<script lang="ts">
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import type { FeedItem } from '$lib/feed';
  import { MOTION_CLASS, popPanel } from '$lib/motion';
  import { findHits, promptTurns } from '$lib/sessionFind';
  import { pushOverlay } from '$lib/overlayStack.svelte';

  let { items, onselect, onclose, triggerEl = null }: {
    items: FeedItem[];
    onselect: (id: string) => void;
    onclose: () => void;
    triggerEl?: HTMLElement | null;
  } = $props();

  let query = $state('');
  let cursor = $state(-1);
  let resultsOpen = $state(true);
  const hits = $derived(query.trim() ? findHits(items, query) : promptTurns(items));
  const total = $derived(hits.length);

  $effect(() => {
    query;
    cursor = -1;
  });

  let panelEl = $state<HTMLElement | null>(null);

  $effect(() => pushOverlay(onclose, { root: () => panelEl, trigger: () => triggerEl }));

  function pick(index: number) {
    const hit = hits[index];
    if (!hit) return;
    cursor = index;
    onselect(hit.id);
  }

  function step(delta: number) {
    if (!total) return;
    pick(cursor < 0 ? (delta > 0 ? 0 : total - 1) : (cursor + delta + total) % total);
  }

  function onkey(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      step(event.shiftKey ? -1 : 1);
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      step(1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      step(-1);
    }
  }

  const autofocus = (node: HTMLInputElement) => {
    node.focus();
    node.select();
  };
</script>


<div class="fixed top-[62px] right-4 z-30 w-[min(460px,calc(100vw-2rem))] sm:top-[68px] sm:right-8" bind:this={panelEl} data-testid="session-find" transition:popPanel>
  <div class="overflow-hidden rounded-2xl border border-brand/35 bg-surface-search/95 shadow-[0_24px_60px_-20px_rgba(0,0,0,0.8)] backdrop-blur-xl">
    <div class="flex h-11 items-center gap-2 px-3">
      <Search class="size-4 shrink-0 text-accent-local-fg" />
      <input
        class="min-w-0 flex-1 bg-transparent text-[13px] text-fg-1 outline-none placeholder:text-fg-4"
        placeholder="Find in session — prompts, messages, tools"
        aria-label="Find in session"
        autocomplete="off"
        spellcheck="false"
        bind:value={query}
        onkeydown={onkey}
        use:autofocus
      />
      <span class="shrink-0 rounded-full bg-brand/15 px-2 py-0.5 font-mono text-[11px] text-accent-local-fg tabular-nums">
        {query.trim()
          ? `${cursor >= 0 ? `${cursor + 1} / ` : ''}${total} match${total === 1 ? '' : 'es'}`
          : `${total} prompt${total === 1 ? '' : 's'}`}
      </span>
      <kbd class="hidden shrink-0 rounded border border-white/10 bg-surface-hover-strong px-1.5 py-0.5 font-mono text-[10px] text-fg-3 sm:inline">ESC</kbd>
      <button type="button" class="ui-press grid size-6 max-sm:size-11 place-items-center rounded-lg bg-surface-hover-strong text-fg-3 hover:text-fg-1" aria-label="Previous match" title="Previous match (Shift+Enter)" disabled={!total} onclick={() => step(-1)}>
        <ArrowUp class="size-3.5" />
      </button>
      <button type="button" class="ui-press grid size-6 max-sm:size-11 place-items-center rounded-lg bg-surface-hover-strong text-fg-3 hover:text-fg-1" aria-label="Next match" title="Next match (Enter)" disabled={!total} onclick={() => step(1)}>
        <ArrowDown class="size-3.5" />
      </button>
      <span class="h-4 w-px shrink-0 bg-white/[0.08]"></span>
      <button type="button" class="ui-press flex h-6 max-sm:min-h-11 shrink-0 items-center gap-1 rounded-lg px-1.5 text-[11px] text-fg-3 hover:bg-surface-hover-strong hover:text-fg-1" aria-expanded={resultsOpen} aria-label="Toggle results" onclick={() => (resultsOpen = !resultsOpen)}>
        Turns ({total})
        <ChevronDown class="size-3 transition-transform {resultsOpen ? 'rotate-180' : ''}" />
      </button>
      <button type="button" class="icon-btn ui-press h-6 w-6 max-sm:size-11" aria-label="Close find" title="Close (Esc)" onclick={onclose}>
        <X class="size-3.5" />
      </button>
    </div>
    {#if resultsOpen}
      <div class="max-h-64 overflow-y-auto border-t border-white/[0.07] pb-1">
        {#if total === 0}
          <p class="px-4 py-3 text-[12px] text-fg-3">
            {query.trim()
              ? `No matches for “${query.trim()}”.`
              : 'No prompts loaded yet — use Load earlier for older turns.'}
          </p>
        {:else}
          <ul>
            {#each hits as hit, index (hit.id)}
              <li>
                <button
                  type="button"
                  data-testid="find-hit"
                  aria-current={cursor === index ? 'true' : undefined}
                  class="flex w-full max-sm:min-h-11 items-center gap-2 px-3 py-1.5 text-left transition-colors hover:bg-surface-hover-strong {cursor === index ? 'bg-surface-highlight' : ''}"
                  onclick={() => pick(index)}
                >
                  <span class="shrink-0 rounded-md border border-white/10 bg-surface-hover-strong px-1.5 py-0.5 font-mono text-[9.5px] text-accent-local-fg">{hit.label}</span>
                  <span class="min-w-0 flex-1 truncate text-[12px] {cursor === index ? 'text-fg-1' : 'text-fg-2'}">{hit.snippet}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
</div>
