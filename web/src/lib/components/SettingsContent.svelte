<script lang="ts">
  import type { Snippet } from 'svelte';
  import { rise, viewSwap } from '$lib/motion';

  let { children }: { children: Snippet } = $props();
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-y-auto" in:viewSwap={{ step: 'standard' }}>
  <div class="mx-auto flex min-h-0 w-full min-w-0 max-w-[920px] flex-1 flex-col pb-4" in:rise={{ amount: 5, delay: 20 }}>
    {@render children()}
  </div>
</div>
