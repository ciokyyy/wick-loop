<script lang="ts">
  import { cn } from '$lib/utils';
  import { rise } from '$lib/motion';
  import { Search, Settings as SettingsIcon } from '@lucide/svelte';

  let {
    onsettings,
    onstatus = () => {},
    onproviders,
    onusage,
    onpalette
  }: {
    onsettings: () => void;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onpalette?: () => void;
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
      class="absolute top-full right-0 z-30 mt-2 flex w-44 flex-col gap-0.5 rounded-xl border border-border bg-surface-2 p-1 shadow-popover"
      transition:rise
    >
    {#if onpalette}
    <button
      type="button"
      role="menuitem"
      class="row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1"
      onclick={() => go(onpalette)}
    >
      <Search class="size-4 shrink-0" />
      Commands
    </button>
    {/if}
    <button
      type="button"
      role="menuitem"
      class="row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1"
      onclick={() => go(onusage)}
    >
      <svg viewBox="0 0 24 24" class="h-4 w-4 shrink-0 fill-none stroke-current stroke-[1.75]" aria-hidden="true"><path d="M3 3v16a2 2 0 0 0 2 2h16" /><path d="M18 17V9" /><path d="M13 17V5" /><path d="M8 17v-3" /></svg>
      Usage
    </button>
    <button
      type="button"
      role="menuitem"
      class="row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1"
      onclick={() => go(onproviders)}
    >
      <svg viewBox="0 0 24 24" class="h-4 w-4 shrink-0 fill-none stroke-current stroke-[1.75]" aria-hidden="true"><path d="M6.3 20.3a2.4 2.4 0 0 0 3.4 0L12 18l-6-6-2.3 2.3a2.4 2.4 0 0 0 0 3.4Z" /><path d="m2 22 3-3" /><path d="M7.5 13.5 10 11" /><path d="M10.5 16.5 13 14" /><path d="m18 3-4 4h6l-4 4" /></svg>
      Providers
    </button>
    <button
      type="button"
      role="menuitem"
      class="row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1"
      onclick={() => go(onstatus)}
    >
      <svg viewBox="0 0 24 24" class="h-4 w-4 shrink-0 fill-none stroke-current stroke-[1.75]" aria-hidden="true"><path d="M22 12h-4l-3 7-4-14-3 7H2" /></svg>
      Status
    </button>
    <button
      type="button"
      role="menuitem"
      class="row flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 hover:text-fg-1"
      onclick={() => go(onsettings)}
    >
      <svg viewBox="0 0 24 24" class="h-4 w-4 shrink-0 fill-none stroke-current stroke-[1.75]" aria-hidden="true"><path d="M21 4h-7" /><path d="M10 4H3" /><path d="M21 12h-9" /><path d="M8 12H3" /><path d="M21 20h-5" /><path d="M12 20H3" /><path d="M14 2v4" /><path d="M8 10v4" /><path d="M16 18v4" /></svg>
      Settings
    </button>
    </div>
  {/if}
</div>

