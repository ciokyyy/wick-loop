<script lang="ts">
  import { cn } from '$lib/utils';
  import { rise } from '$lib/motion';
  import { Activity, ChartColumn, Plug, Search, Settings as SettingsIcon, SlidersHorizontal } from '@lucide/svelte';
  import { pluginStore } from '$lib/plugins/store.svelte';
  let {
    onsettings,
    onproject,
    projectName = '',
    onstatus = () => {},
    onproviders,
    onusage,
    onpalette,
    active = ''
  }: {
    onsettings: () => void;
    onproject?: () => void;
    projectName?: string;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onpalette?: () => void;
    active?: string;
  } = $props();

  let moreOpen = $state(false);
  let moreBox: HTMLElement | undefined = $state();

  function go(open: () => void) {
    moreOpen = false;
    open();
  }

  $effect(() => {
    if (!moreOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (moreBox && event.target instanceof Node && !moreBox.contains(event.target)) moreOpen = false;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') moreOpen = false;
    };
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  });
</script>

<div class="relative shrink-0" bind:this={moreBox}>
  <button
    type="button"
    class={cn(
      'grid size-9 shrink-0 place-items-center rounded-lg transition-colors',
      moreOpen ? 'bg-surface-2 text-fg-1' : 'text-fg-2 hover:bg-surface-2 hover:text-fg-1'
    )}
    aria-label="Settings"
    aria-haspopup="menu"
    aria-expanded={moreOpen}
    onclick={() => (moreOpen = !moreOpen)}
  >
    <SettingsIcon class="size-4" />
  </button>
  {#if moreOpen}
    <div
      role="menu"
      aria-label="Settings navigation"
      class="absolute top-full right-0 z-30 mt-2 flex w-52 flex-col rounded-xl border border-border-strong bg-surface-2/95 p-1.5 shadow-popover backdrop-blur-md"
      transition:rise
    >
      {#if onproject}
        <p class="px-2.5 pt-1 pb-1 text-[10px] font-medium tracking-wide text-fg-4 uppercase">Project · {projectName}</p>
        {@render item('Project settings', SlidersHorizontal, onproject, 'project')}
      {/if}
      <p class="px-2.5 {onproject ? 'pt-2' : 'pt-1'} pb-1 text-[10px] font-medium tracking-wide text-fg-4 uppercase">Global</p>
      {@render item('Settings', SettingsIcon, onsettings, 'settings')}
      {@render item('Providers', Plug, onproviders, 'providers')}
      {#if pluginStore.isEnabled('plugin.usage')}
        {@render item('Usage', ChartColumn, onusage, 'usage')}
      {/if}
      {#if pluginStore.isEnabled('plugin.status')}
        {@render item('Status', Activity, onstatus, 'status')}
      {/if}
      {#if onpalette}
        <div class="my-1 h-px bg-border"></div>
        {@render item('Commands', Search, onpalette, 'commands')}
      {/if}
    </div>
  {/if}
</div>

{#snippet item(label: string, Icon: typeof SettingsIcon, run: () => void, key: string)}
  <button
    type="button"
    role="menuitem"
    class={cn(
      'row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1',
      active === key && 'bg-surface-1 text-fg-1'
    )}
    onclick={() => go(run)}
  >
    <Icon class="size-4 shrink-0" />
    {label}
  </button>
{/snippet}
