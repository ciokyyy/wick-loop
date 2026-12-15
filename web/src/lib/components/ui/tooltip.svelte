<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Tooltip as TooltipPrimitive, TooltipTrigger, TooltipContent } from '@ui-sdk/svelte/tooltip';
  import { MOTION_CLASS } from '$lib/motion';
  import { cn } from '$lib/utils';

  let {
    label,
    side = 'bottom',
    class: className = '',
    pressed,
    onclick,
    children
  }: {
    label: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    class?: string;
    pressed?: boolean;
    onclick?: (event: MouseEvent) => void;
    children?: Snippet;
  } = $props();
</script>

<TooltipPrimitive>
  <TooltipTrigger
    type="button"
    class={cn('ui-focus-ring', className)}
    aria-label={label}
    aria-pressed={pressed}
    {onclick}
  >
    {@render children?.()}
  </TooltipTrigger>
  <TooltipContent
    {side}
    sideOffset={6}
    class={cn(MOTION_CLASS.popup, 'z-[80] max-w-64 rounded-lg border border-border-strong bg-surface-2 px-2.5 py-1.5 text-[11px] font-medium text-fg-2 shadow-popover')}
  >
    {label}
  </TooltipContent>
</TooltipPrimitive>
