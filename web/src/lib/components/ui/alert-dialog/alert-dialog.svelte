<script lang="ts">
  import { AlertDialog as AlertDialogPrimitive } from '@ui-sdk/svelte/alert-dialog';
  import type { Snippet } from 'svelte';
  import { pushOverlay } from '$lib/overlayStack.svelte';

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

<AlertDialogPrimitive bind:open onOpenChange={(next) => onOpenChange?.(next)}>
  {@render children?.()}
</AlertDialogPrimitive>
