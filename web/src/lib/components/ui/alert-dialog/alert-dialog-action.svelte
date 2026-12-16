<script lang="ts">
  import { AlertDialogClose } from '@ui-sdk/svelte/alert-dialog';
  import { cn } from '$lib/utils';
  import type { Snippet } from 'svelte';

  let {
    class: className = '',
    onclick,
    children
  }: {
    class?: string;
    onclick?: (event: MouseEvent) => void | Promise<void>;
    children?: Snippet;
  } = $props();
</script>

<AlertDialogClose
  value="confirm"
  class={cn('btn btn-pri ui-press', className)}
  onclick={(event) => onclick?.(event)}
>
  {@render children?.()}
</AlertDialogClose>
