<script lang="ts">
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import type { FeedItem } from '$lib/feed';
  import { MOTION_CLASS, popPanel } from '$lib/motion';
  import { findHits, promptTurns } from '$lib/sessionFind';

  let { items, onselect, onclose }: {
    items: FeedItem[];
    onselect: (id: string) => void;
    onclose: () => void;
  } = $props();

  let query = $state('');
  let cursor = $state(-1);
  const hits = $derived(query.trim() ? findHits(items, query) : promptTurns(items));
  const total = $derived(hits.length);

  $effect(() => {
    query;
    cursor = -1;
  });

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

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Escape') onclose();
  }}
/>

<div
  class="m-2 shrink-0 overflow-hidden rounded-xl border border-border-strong bg-surface-2/95 shadow-popover backdrop-blur-2xl"
  data-testid="session-find"
  transition:popPanel
>
  <div class="flex h-11 items-center gap-2 px-3.5">
    <Search class="size-4 shrink-0 text-fg-3" />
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
    <span class="shrink-0 font-mono text-[12px] text-fg-3 tabular-nums">
      {query.trim()
        ? `${cursor >= 0 ? `${cursor + 1} / ` : ''}${total} match${total === 1 ? '' : 'es'}`
        : `${total} prompt${total === 1 ? '' : 's'}`}
    </span>
    <kbd class="hidden shrink-0 rounded border border-border bg-surface-1 px-1.5 py-0.5 font-mono text-[10px] text-fg-3 sm:inline">ESC</kbd>
    <button
      type="button"
      class="icon-btn {MOTION_CLASS.press}"
      aria-label="Previous match"
      title="Previous match (Shift+Enter)"
      disabled={!total}
      onclick={() => step(-1)}
    >
      <ArrowUp class="size-4" />
    </button>
    <button
      type="button"
      class="icon-btn {MOTION_CLASS.press}"
      aria-label="Next match"
      title="Next match (Enter)"
      disabled={!total}
      onclick={() => step(1)}
    >
      <ArrowDown class="size-4" />
    </button>
    <button type="button" class="icon-btn {MOTION_CLASS.press}" aria-label="Close find" title="Close (Esc)" onclick={onclose}>
      <X class="size-4" />
    </button>
  </div>
  <div class="max-h-64 overflow-y-auto border-t border-border/70 pb-1">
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
              class="flex w-full items-center gap-2 px-3.5 py-1.5 text-left transition-colors hover:bg-surface-3 {cursor === index
              ? 'bg-surface-3'
              : ''}"
              onclick={() => pick(index)}
            >
              <span class="chip shrink-0">{hit.label}</span>
              <span
                class="min-w-0 flex-1 truncate text-[12px] {cursor === index ? 'text-fg-1' : 'text-fg-2'}"
              >{hit.snippet}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>
