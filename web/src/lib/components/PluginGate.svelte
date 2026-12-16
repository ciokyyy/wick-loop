<script lang="ts">
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { rise } from '$lib/motion';

  let { pluginId, title, description, scope = 'global', children }: {
    pluginId: string;
    title: string;
    description: string;
    scope?: 'local' | 'global';
    children?: import('svelte').Snippet;
  } = $props();
  const palette = $derived(
    scope === 'local'
      ? '[--brand:var(--accent-local)] [--ring:var(--accent-local)]'
      : '[--brand:var(--accent-global)] [--ring:var(--accent-global)]'
  );
</script>

{#if !pluginStore.loaded}
  <div class="flex flex-1 flex-col {palette}" role="status" aria-label="Loading plugin">
    <div class="mx-auto flex w-full max-w-[920px] flex-col gap-4 px-4 py-6 sm:px-6" in:rise={{ amount: 6 }}>
      <div class="flex items-center gap-2">
        <div class="live-shimmer h-5 w-32 rounded-md bg-surface-2"></div>
        <div class="live-shimmer h-4 w-16 rounded-full bg-surface-2/70"></div>
      </div>
      <div class="rounded-2xl border border-border bg-surface-1/75 p-4 shadow-card">
        <div class="flex flex-col gap-2">
          <div class="live-shimmer h-4 w-1/3 rounded bg-surface-2"></div>
          <div class="live-shimmer h-3 w-2/3 rounded bg-surface-2/70"></div>
          <div class="live-shimmer h-3 w-1/2 rounded bg-surface-2/60"></div>
        </div>
      </div>
      <span class="sr-only">Loading…</span>
    </div>
  </div>
{:else if pluginStore.isEnabled(pluginId)}
  {@render children?.()}
{:else}
  <div class="flex flex-1 items-center justify-center p-4 {palette}" in:rise={{ amount: 6 }}>
    <div class="w-full max-w-[460px]">
      <wick-empty-state {title} {description}></wick-empty-state>
    </div>
  </div>
{/if}
