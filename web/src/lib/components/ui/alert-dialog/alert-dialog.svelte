<script lang="ts">
  import { AlertDialog as AlertDialogPrimitive } from '@ui-sdk/svelte/alert-dialog';
  import type { Snippet } from 'svelte';

  let {
    open = $bindable(false),
    onOpenChange,
    children
  }: {
    open?: boolean;
    onOpenChange?: (open: boolean) => void;
    children?: Snippet;
  } = $props();
</script>

<AlertDialogPrimitive bind:open onOpenChange={(next) => onOpenChange?.(next)}>
  {@render children?.()}
</AlertDialogPrimitive>
