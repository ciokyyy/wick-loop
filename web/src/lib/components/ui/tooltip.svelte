<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Tooltip as TooltipPrimitive, TooltipTrigger, TooltipContent } from '@ui-sdk/svelte/tooltip';
  import { MOTION_CLASS } from '$lib/motion';
  import { cn } from '$lib/utils';

  let {
    label,
    shortcut,
    side = 'bottom',
    class: className = '',
    pressed,
    current,
    disabled = false,
    onclick,
    children
  }: {
    label: string;
    shortcut?: string;
    side?: 'top' | 'right' | 'bottom' | 'left';
    class?: string;
    pressed?: boolean;
    current?: boolean;
    disabled?: boolean;
    onclick?: (event: MouseEvent) => unknown;
    children?: Snippet;
  } = $props();
</script>

<TooltipPrimitive>
  <TooltipTrigger
    type="button"
    class={cn('ui-focus-ring h-auto border-0 bg-transparent px-0 py-0 shadow-none aria-disabled:opacity-40', className)}
    aria-label={label}
    aria-pressed={pressed}
    aria-current={current ? 'page' : undefined}
    aria-disabled={disabled || undefined}
    onclick={(event) => {
      if (disabled) {
        event.preventDefault();
        return;
      }
      onclick?.(event);
    }}
  >
    {@render children?.()}
  </TooltipTrigger>
  <TooltipContent
    {side}
    sideOffset={6}
    class={cn(MOTION_CLASS.popup, 'z-[80] flex max-w-64 items-center gap-2 rounded-lg border border-border-strong bg-surface-2/95 px-2.5 py-1.5 text-[11px] font-medium text-fg-2 shadow-popover backdrop-blur-xl')}
  >
    <span>{label}</span>
    {#if shortcut}
      <kbd class="rounded border border-border-strong bg-surface-3/80 px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-3">{shortcut}</kbd>
    {/if}
  </TooltipContent>
</TooltipPrimitive>
