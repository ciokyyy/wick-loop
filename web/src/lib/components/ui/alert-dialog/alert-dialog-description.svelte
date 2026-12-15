<script lang="ts">
  import { AlertDialogDescription as AlertDialogDescriptionPrimitive } from '@ui-sdk/svelte/alert-dialog';
  import { cn } from '$lib/utils.js';
  import type { Snippet } from 'svelte';

  let {
    class: className = '',
    children
  }: {
    class?: string;
    children?: Snippet;
  } = $props();
</script>

<AlertDialogDescriptionPrimitive class={cn('text-sm text-fg-3 text-balance md:text-pretty', className)}>
  {@render children?.()}
</AlertDialogDescriptionPrimitive>
