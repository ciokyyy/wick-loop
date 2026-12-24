<script lang="ts">
  import type { Snippet } from 'svelte';
  import { blockOutgoingLayer, fadeAt, restoreIncomingLayer, rise, viewSwap } from '$lib/motion';

  let { children, direction = 1, animate = true }: { children: Snippet; direction?: 1 | -1; animate?: boolean } = $props();
  const block = $derived(animate ? blockOutgoingLayer : undefined);
  const restore = $derived(animate ? restoreIncomingLayer : undefined);
</script>

<div
  class="col-start-1 row-start-1 flex min-h-0 flex-1 flex-col overflow-y-auto"
  in:viewSwap|global={animate ? { axis: 'x', direction, step: 'standard' } : { skip: true }}
  out:fadeAt|global={animate ? { step: 'exit' } : { skip: true }}
  onoutrostart={block}
  onintrostart={restore}
>
  <div class="mx-auto flex min-h-0 w-full min-w-0 max-w-[920px] flex-1 flex-col pb-4" in:rise|global={animate ? { amount: 5, delay: 20 } : { skip: true }}>
    {@render children()}
  </div>
</div>
