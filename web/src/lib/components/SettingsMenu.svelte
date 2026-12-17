<script lang="ts">
  import { sheetSlide } from '$lib/motion';
  import { cn } from '$lib/utils';
  import Activity from '@lucide/svelte/icons/activity';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import Plug from '@lucide/svelte/icons/plug';
  import Search from '@lucide/svelte/icons/search';
  import SettingsIcon from '@lucide/svelte/icons/settings';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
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

  function go(open: () => void) {
    moreOpen = false;
    open();
  }

  const labelClass = 'px-1 pt-2 font-mono text-[9.5px] font-medium tracking-[0.08em] text-fg-4 uppercase';
  function toBody(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }
</script>
<svelte:window onkeydown={(event) => { if (event.key === 'Escape') moreOpen = false; }} />
<button
  type="button"
  aria-label="Settings"
  aria-expanded={moreOpen}
  class={cn(
    'inline-grid size-11 sm:size-9 shrink-0 place-items-center rounded-xl border border-border/80 bg-surface-1/80 p-0 text-fg-2 shadow-none transition-colors hover:border-border-strong hover:bg-surface-2 hover:text-fg-1 ui-focus-ring ui-press',
    moreOpen && 'border-border-strong bg-surface-2 text-fg-1'
  )}
  onclick={() => (moreOpen = true)}
>
  <SettingsIcon class="size-4" />
</button>
{#if moreOpen}
  <aside
    class="fixed inset-0 z-40 flex flex-col bg-[#0B0D14] safe-pt safe-pb"
    aria-label="Menu"
    use:toBody
    in:sheetSlide|global={{ side: 'right' }}
  >
    <header class="flex h-12 shrink-0 items-center gap-2 border-b border-white/[0.07] px-2.5">
      <button
        type="button"
        class="ui-press inline-flex size-11 shrink-0 items-center justify-center rounded-xl bg-[#181C28] text-fg-1 transition-colors hover:text-[#FFB37A]"
        title="Back"
        aria-label="Back"
        onclick={() => (moreOpen = false)}
      ><span class="text-[15px] leading-none">←</span></button>
      <span class="min-w-0 flex-1 truncate font-display text-[13px] font-semibold text-fg-1">Menu</span>
    </header>
    <nav aria-label="Menu" class="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-3">
      {#if onproject}
        <p class={labelClass}>Project · {projectName}</p>
        {@render item('Project settings', SlidersHorizontal, onproject, 'project')}
      {/if}
      <p class={labelClass}>Global</p>
      {@render item('Settings', SettingsIcon, onsettings, 'settings')}
      {@render item('Providers', Plug, onproviders, 'providers')}
      {#if pluginStore.isEnabled('plugin.usage')}
        {@render item('Usage', ChartColumn, onusage, 'usage')}
      {/if}
      {#if pluginStore.isEnabled('plugin.status')}
        {@render item('Status', Activity, onstatus, 'status')}
      {/if}
      {#if onpalette}
        <p class={labelClass}>Commands</p>
        {@render item('Commands', Search, onpalette, 'commands')}
      {/if}
    </nav>
  </aside>
{/if}

{#snippet item(label: string, Icon: typeof SettingsIcon, run: () => void, key: string)}
  <button
    type="button"
    class={cn(
      'ui-press flex min-h-12 items-center gap-3 rounded-2xl border border-white/[0.06] bg-[#121520] px-3.5 py-3 text-left font-display text-[13.5px] font-semibold text-fg-1 transition-colors hover:border-white/[0.14] hover:bg-[#181C28]',
      active === key && 'border-white/[0.14] bg-surface-1'
    )}
    onclick={() => go(run)}
  >
    <Icon class="size-4 shrink-0 text-[#FFB37A]" />
    <span class="flex-1">{label}</span>
    <span class="text-[#7A819A]" aria-hidden="true">›</span>
  </button>
{/snippet}
