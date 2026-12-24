<script lang="ts">
  import { Dialog as DialogPrimitive } from '@ui-sdk/svelte/dialog';
  import { pushOverlay } from '$lib/overlayStack.svelte';
  import type { Snippet } from 'svelte';

  let {
    open = $bindable(false),
    onOpenChange,
    nested = false,
    children
  }: {
    open?: boolean;
    onOpenChange?: (open: boolean) => void;
    nested?: boolean;
    children?: Snippet;
  } = $props();

  $effect(() => {
    if (!open) return;
    return pushOverlay(() => {
      open = false;
      onOpenChange?.(false);
    }, { nested });
  });
</script>

<DialogPrimitive bind:open onOpenChange={(next) => onOpenChange?.(next)}>
  {@render children?.()}
</DialogPrimitive>
