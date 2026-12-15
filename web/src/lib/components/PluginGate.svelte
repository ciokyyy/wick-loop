<script lang="ts">
  import { pluginStore } from '$lib/plugins/store.svelte';

  let { pluginId, title, description, children }: {
    pluginId: string;
    title: string;
    description: string;
    children?: import('svelte').Snippet;
  } = $props();
</script>

{#if !pluginStore.loaded}
  <div class="grid flex-1 place-items-center text-[13px] text-fg-3" role="status">Loading…</div>
{:else if pluginStore.isEnabled(pluginId)}
  {@render children?.()}
{:else}
  <wick-empty-state {title} {description}></wick-empty-state>
{/if}
