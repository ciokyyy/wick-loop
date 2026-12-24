<script lang="ts">
  import {
    ScrollArea,
    ScrollAreaContent,
    ScrollAreaScrollbar,
    ScrollAreaThumb,
    ScrollAreaViewport
  } from '@ui-sdk/svelte/scroll-area';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils';

  let {
    label,
    maxHeight = 'max-h-[320px]',
    class: className = '',
    viewportClass = '',
    horizontal = false,
    children
  }: {
    label: string;
    maxHeight?: string;
    class?: string;
    viewportClass?: string;
    horizontal?: boolean;
    children: Snippet;
  } = $props();
</script>

<ScrollArea type="auto" class={cn('relative overflow-hidden', className)}>
  <ScrollAreaViewport
    role="region"
    aria-label={label}
    class={cn(
      'w-full overflow-y-auto overscroll-contain',
      horizontal ? 'overflow-x-auto' : 'overflow-x-hidden',
      maxHeight,
      viewportClass
    )}
  >
    <ScrollAreaContent class="min-w-full">{@render children()}</ScrollAreaContent>
  </ScrollAreaViewport>
  <div
    aria-hidden="true"
    class="pointer-events-none absolute inset-x-0 top-0 z-[5] bg-gradient-to-b from-surface-0/65 to-transparent"
    style="--scroll-area-overflow-y-start: inherit; height: min(1rem, var(--scroll-area-overflow-y-start, 0px));"
  ></div>
  <div
    aria-hidden="true"
    class="pointer-events-none absolute inset-x-0 bottom-0 z-[5] bg-gradient-to-t from-surface-0/65 to-transparent"
    style="--scroll-area-overflow-y-end: inherit; height: min(1rem, var(--scroll-area-overflow-y-end, 0px));"
  ></div>
  <ScrollAreaScrollbar
    orientation="vertical"
    class="pointer-events-auto absolute top-1 right-1 bottom-1 z-10 flex w-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
  >
    <ScrollAreaThumb
      class="relative flex-1 rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]"
    />
  </ScrollAreaScrollbar>
  {#if horizontal}
    <ScrollAreaScrollbar
      orientation="horizontal"
      class="pointer-events-auto absolute right-1 bottom-1 left-1 z-10 flex h-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
    >
      <ScrollAreaThumb
        class="relative rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]"
      />
    </ScrollAreaScrollbar>
  {/if}
</ScrollArea>
