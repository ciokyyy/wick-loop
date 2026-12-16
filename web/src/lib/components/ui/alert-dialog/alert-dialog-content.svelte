<script lang="ts">
  import {
    AlertDialogBackdrop,
    AlertDialogContent as AlertDialogContentPrimitive
  } from '@ui-sdk/svelte/alert-dialog';
  import { cn } from '$lib/utils.js';
  import type { Snippet } from 'svelte';

  let {
    class: className = '',
    size = 'default',
    children
  }: {
    class?: string;
    size?: 'default' | 'sm';
    children?: Snippet;
  } = $props();
</script>

<AlertDialogBackdrop class="ui-backdrop fixed inset-0 z-50 bg-[var(--ui-overlay)] backdrop-blur-sm" />
<AlertDialogContentPrimitive
  data-size={size}
  class={cn(
    'ui-popup bg-surface-2 text-fg-1 gap-6 rounded-xl p-6 shadow-popover ring-1 ring-border-strong fixed top-1/2 left-1/2 z-50 grid w-full -translate-x-1/2 -translate-y-1/2 outline-none',
    size === 'sm' ? 'max-w-xs' : 'max-w-xs sm:max-w-lg',
    className
  )}
>
  {@render children?.()}
</AlertDialogContentPrimitive>
