<script lang="ts">
  import { SlidersHorizontal } from '@lucide/svelte';

  let { onopenproject }: { onopenproject: () => void } = $props();
</script>

<button
  type="button"
  class="grid size-9 shrink-0 place-items-center rounded-lg text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1"
  aria-label="Project settings"
  title="Project settings"
  onclick={onopenproject}
>
  <SlidersHorizontal class="size-4" />
</button>
