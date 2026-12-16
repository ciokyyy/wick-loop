<script lang="ts">
  import { PopoverContent as PopoverContentPrimitive } from '@ui-sdk/svelte/popover';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils.js';

  let {
    class: className = '',
    side = 'bottom',
    align = 'center',
    sideOffset = 4,
    alignOffset = 0,
    children,
    ...restProps
  }: {
    class?: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    align?: 'start' | 'center' | 'end';
    sideOffset?: number;
    alignOffset?: number;
    children?: Snippet;
    [key: string]: unknown;
  } = $props();
</script>

<PopoverContentPrimitive
  {...restProps}
  {side}
  {align}
  {sideOffset}
  {alignOffset}
  class={cn(
    'ui-popup flex flex-col gap-4 rounded-xl border border-border-strong bg-surface-2 p-4 text-sm text-fg-1 shadow-popover z-50 w-72 outline-hidden',
    className
  )}
  style="transform-origin: var(--transform-origin)"
>
  {@render children?.()}
</PopoverContentPrimitive>
