<script lang="ts">
  import { untrack } from 'svelte';
  import { mountExternalPlugin, type HostApiExtras, type MountedPluginHandle } from '$lib/plugins/runtime';

  let {
    pluginId,
    entry,
    css = null,
    generation,
    hostApiOptions = {},
    onReload
  }: {
    pluginId: string;
    entry: string;
    css?: string | null;
    generation: number;
    hostApiOptions?: HostApiExtras;
    onReload?: () => void;
  } = $props();

  let host: HTMLDivElement | undefined = $state();
  let error: string | null = $state(null);
  let mounted: MountedPluginHandle | null = null;

  function handleReload() {
    error = null;
    onReload?.();
  }

  function handleReloadKey(event: KeyboardEvent) {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      handleReload();
    }
  }

  $effect(() => {
    void generation;
    error = null;
  });

  $effect(() => {
    const plugin = pluginId;
    const moduleEntry = entry;
    const stylesheet = css;
    const version = generation;
    const hostEl = host;
    const options = untrack(() => hostApiOptions);
    if (!hostEl) return;
    const controller = new AbortController();
    let active = true;
    error = null;
    mounted = null;
    void mountExternalPlugin(hostEl, {
      pluginId: plugin,
      entry: moduleEntry,
      css: stylesheet,
      generation: version,
      hostApiOptions: options,
      signal: controller.signal
    })
      .then((handle) => {
        if (!active) {
          handle.unmount();
          return;
        }
        mounted = handle;
      })
      .catch((cause: unknown) => {
        if (!active || controller.signal.aborted) return;
        error = cause instanceof Error ? cause.message : String(cause);
      });
    return () => {
      active = false;
      controller.abort();
      if (mounted) {
        mounted.unmount();
        mounted = null;
      }
    };
  });
</script>

{#if error}
  <wick-empty-state title="Plugin failed to load" description={error}>
    <wick-button role="button" tabindex="0" onclick={handleReload} onkeydown={handleReloadKey}>Reload plugin</wick-button>
  </wick-empty-state>
{:else}
  <div class="plugin-host" bind:this={host}></div>
{/if}

<style>
  .plugin-host {
    display: block;
    min-height: 0;
  }
</style>
