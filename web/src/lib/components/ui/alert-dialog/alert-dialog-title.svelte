<script lang="ts">
  import { AlertDialogTitle as AlertDialogTitlePrimitive } from '@ui-sdk/svelte/alert-dialog';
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

<AlertDialogTitlePrimitive class={cn('text-lg font-medium', className)}>
  {@render children?.()}
</AlertDialogTitlePrimitive>
