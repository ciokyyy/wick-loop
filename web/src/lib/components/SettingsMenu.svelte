<script lang="ts">
  import {
    Menu,
    MenuContent,
    MenuGroup,
    MenuGroupLabel,
    MenuItem,
    MenuItemIcon,
    MenuSeparator,
    MenuTrigger
  } from '@ui-sdk/svelte/menu';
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

  const labelClass = 'px-2.5 pt-1 pb-1 font-mono text-[9.5px] font-medium tracking-[0.08em] text-fg-4 uppercase';
</script>

<svelte:window onkeydown={(event) => { if (event.key === 'Escape') moreOpen = false; }} />
<Menu bind:open={moreOpen}>
  <MenuTrigger
    aria-label="Settings"
    class={cn(
      'inline-grid size-11 sm:size-9 shrink-0 place-items-center rounded-xl border border-border/80 bg-surface-1/80 p-0 text-fg-2 shadow-none transition-colors hover:border-border-strong hover:bg-surface-2 hover:text-fg-1 ui-focus-ring ui-press',
      moreOpen && 'border-border-strong bg-surface-2 text-fg-1'
    )}
  >
    <SettingsIcon class="size-4" />
  </MenuTrigger>
  <MenuContent
    side="bottom"
    align="end"
    sideOffset={8}
    aria-label="Settings navigation"
    class="ui-popup z-50 flex w-56 flex-col rounded-2xl border border-white/[0.14] bg-[#131722]/98 p-1.5 text-fg-1 shadow-[0_24px_60px_-20px_rgba(0,0,0,0.85)] backdrop-blur-xl"
  >
    {#if onproject}
      <MenuGroup>
        <MenuGroupLabel class={labelClass}>Project · {projectName}</MenuGroupLabel>
        {@render item('Project settings', SlidersHorizontal, onproject, 'project')}
      </MenuGroup>
    {/if}
    <MenuGroup>
      <MenuGroupLabel class={cn(labelClass, onproject && 'pt-2')}>Global</MenuGroupLabel>
      {@render item('Settings', SettingsIcon, onsettings, 'settings')}
      {@render item('Providers', Plug, onproviders, 'providers')}
      {#if pluginStore.isEnabled('plugin.usage')}
        {@render item('Usage', ChartColumn, onusage, 'usage')}
      {/if}
      {#if pluginStore.isEnabled('plugin.status')}
        {@render item('Status', Activity, onstatus, 'status')}
      {/if}
    </MenuGroup>
    {#if onpalette}
      <MenuSeparator class="my-1 h-px bg-white/[0.07]" />
      <MenuGroup>
        <MenuGroupLabel class={labelClass}>Commands</MenuGroupLabel>
        {@render item('Commands', Search, onpalette, 'commands')}
      </MenuGroup>
    {/if}
  </MenuContent>
</Menu>

{#snippet item(label: string, Icon: typeof SettingsIcon, run: () => void, key: string)}
  <MenuItem
    value={key}
    label={label}
    class={cn(
      'flex cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[12px] text-fg-2 transition-colors data-[highlighted]:bg-[#1E2334] data-[highlighted]:text-fg-1',
      active === key && 'bg-surface-1 text-fg-1'
    )}
    onSelect={() => go(run)}
  >
    <MenuItemIcon><Icon class="size-4 shrink-0" /></MenuItemIcon>
    {label}
  </MenuItem>
{/snippet}
