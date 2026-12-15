<script lang="ts">
  import { PopoverTrigger as PopoverTriggerPrimitive } from '@ui-sdk/svelte/popover';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils.js';

  let {
    class: className = '',
    render,
    children,
    ...restProps
  }: {
    class?: string;
    render?: Snippet<[any]>;
    children?: Snippet;
    [key: string]: unknown;
  } = $props();
</script>

<PopoverTriggerPrimitive {...restProps} class={cn(className)} {render}>
  {@render children?.()}
</PopoverTriggerPrimitive>
