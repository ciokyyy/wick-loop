<script lang="ts">
  import { Popover as PopoverPrimitive } from '@ui-sdk/svelte/popover';
  import type { Snippet } from 'svelte';
  import { pushOverlay } from '$lib/overlayStack.svelte';

  let {
    open = $bindable(false),
    onOpenChange,
    children
  }: {
    open?: boolean;
    onOpenChange?: (open: boolean) => void;
    children?: Snippet;
  } = $props();

  $effect(() => {
    if (!open) return;
    return pushOverlay(() => {
      open = false;
      onOpenChange?.(false);
    });
  });
</script>

<PopoverPrimitive bind:open onOpenChange={(next) => onOpenChange?.(next)}>
  {@render children?.()}
</PopoverPrimitive>
