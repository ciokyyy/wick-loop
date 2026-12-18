<script lang="ts">
  import { untrack } from 'svelte';
  import { popPanel, rise } from '$lib/motion';
  import { mountExternalPlugin, type HostApiExtras, type MountedPluginHandle } from '$lib/plugins/runtime';

  let {
    pluginId,
    entry,
    css = null,
    generation,
    hostApiOptions = {},
    onReload,
    onReady,
    onUnready,
    fill = false
  }: {
    pluginId: string;
    entry: string;
    css?: string | null;
    hostApiOptions?: HostApiExtras;
    generation: number;
    onReload?: () => void;
    onReady?: () => void;
    onUnready?: () => void;
    fill?: boolean;
  } = $props();

  let host: HTMLDivElement | undefined = $state();
  let error: string | null = $state(null);
  let ready = $state(false);

  function handleReload() {
    error = null;
    ready = false;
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
    let handle: MountedPluginHandle | null = null;
    error = null;
    ready = false;
    void mountExternalPlugin(hostEl, {
      pluginId: plugin,
      entry: moduleEntry,
      css: stylesheet,
      generation: version,
      hostApiOptions: options,
      signal: controller.signal
    })
      .then((mounted) => {
        if (!active) {
          mounted.unmount();
          return;
        }
        handle = mounted;
        ready = true;
        onReady?.();
      })
      .catch((cause: unknown) => {
        if (!active || controller.signal.aborted) return;
        error = cause instanceof Error ? cause.message : String(cause);
        ready = false;
      });
    return () => {
      active = false;
      controller.abort();
      if (handle) {
        handle.unmount();
        handle = null;
      }
      onUnready?.();
    };
  });
</script>

{#if error}
  <div class="plugin-recovery flex min-h-[220px] w-full items-center justify-center p-4 [--brand:var(--accent-global)] [--brand-strong:#7bb7fb] [--brand-fg:#090a0f] [--ring:var(--accent-global)]" in:popPanel>
    <wick-empty-state title="Plugin failed to load" description={error}>
      <div class="mt-1 flex w-full max-w-[460px] flex-col items-center gap-3">
        <pre class="max-h-40 w-full overflow-auto whitespace-pre-wrap break-words rounded-lg border border-code-border bg-code-bg px-3 py-2 text-left font-mono text-[11px] leading-relaxed text-status-failed">{error}</pre>
        <wick-button variant="primary" role="button" tabindex="0" onclick={handleReload} onkeydown={handleReloadKey}>Reload plugin</wick-button>
      </div>
    </wick-empty-state>
  </div>
{:else}
  <div class="relative {fill ? 'plugin-fill h-full min-h-0' : 'min-h-[120px]'} [--brand:var(--accent-global)] [--brand-strong:#7bb7fb] [--brand-fg:#090a0f] [--ring:var(--accent-global)]">
    <div class="plugin-host" bind:this={host}></div>
    {#if !ready}
      <div class="pointer-events-none absolute inset-0 flex flex-col gap-2 rounded-xl p-2" aria-hidden="true" in:rise={{ amount: 4 }}>
        <div class="live-shimmer h-4 w-1/3 rounded bg-surface-2"></div>
        <div class="live-shimmer h-3 w-2/3 rounded bg-surface-2/70"></div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .plugin-host {
    display: block;
    min-height: 0;
  }

  .plugin-fill .plugin-host {
    height: 100%;
  }

  .plugin-recovery :global(wick-empty-state) {
    display: block;
    width: 100%;
    max-width: 540px;
  }

  .plugin-recovery :global(wick-empty-state::part(empty)) {
    border-style: solid;
    border-color: color-mix(in srgb, var(--status-failed) 32%, var(--border));
    border-radius: 16px;
    background: var(--surface-1);
    box-shadow: var(--shadow-card);
    padding: 22px 18px;
  }

  .plugin-recovery :global(wick-empty-state::part(description)) {
    display: none;
  }
</style>
