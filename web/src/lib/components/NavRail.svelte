<script lang="ts">
  import type { Component } from 'svelte';
  import { cn } from '$lib/utils';
  import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import { navRuntime, resolveIcon, type SidebarNavItem } from '$lib/nav';
  import '$lib/plugins/builtins';
  import { resolveSlot } from '$lib/plugins/slots.svelte';
  import Tooltip from './ui/tooltip.svelte';

  let {
    collapsed = false,
    active = '',
    projectId = null,
    projectName = '',
    ready = true,
    oncollapse = () => {},
    onnew = () => {},
    onproject = () => {},
    onsearch = () => {}
  }: {
    collapsed?: boolean;
    active?: string;
    projectId?: string | null;
    projectName?: string;
    ready?: boolean;
    oncollapse?: () => void;
    onnew?: () => void;
    onproject?: () => void;
    onsearch?: () => void;
  } = $props();

  type NavItem = { key: string; label: string; icon: Component; open: () => void; activeKey: string };

  function openItem(item: SidebarNavItem) {
    if (item.open) return item.open();
    if (!item.href) return;
    const href = item.href(projectId);
    const runtime = navRuntime();
    if (runtime) runtime.navigate(href);
    else window.location.assign(href);
  }

  const items = $derived<NavItem[]>(
    resolveSlot('sidebar.nav')
      .filter((item) => ready || item.pluginId === 'core')
      .map((item) => ({
        key: item.id,
        label: item.label,
        icon: resolveIcon(item.icon),
        open: () => openItem(item),
        activeKey: item.view ?? item.id
      }))
  );
  const nav: NavItem[] = $derived(items.filter((item) => item.key !== 'core.sidebar.project' && item.key !== 'core.sidebar.settings'));
  const twins: NavItem[] = $derived(items.filter((item) => item.key === 'core.sidebar.project' || item.key === 'core.sidebar.settings'));
  const GLOBAL_ROUTES = new Set(['settings', 'providers', 'usage', 'status', 'plugins', 'prompts']);
  const activeTone = $derived(GLOBAL_ROUTES.has(active) ? 'global' : 'local');
</script>

{#if collapsed}
  <div class="flex min-h-0 flex-1 flex-col items-center gap-1 px-2 py-2.5">
    <Tooltip label="Show sidebar" shortcut="⌘B" side="right" class="ui-press grid size-9 place-items-center rounded-xl text-fg-4 transition-colors hover:bg-[#161A27] hover:text-fg-1" onclick={oncollapse}>
      <PanelLeftOpen class="size-[17px]" />
    </Tooltip>
    <Tooltip label={projectName || 'Project'} side="right" class="mt-1 grid size-9 place-items-center rounded-xl border border-white/10 bg-[#161A27] font-display text-[13px] font-semibold text-[#EEA78C]" onclick={onproject}>
      {projectName.charAt(0).toUpperCase() || 'W'}
    </Tooltip>
    <div class="my-1 h-px w-6 bg-white/[0.08]" aria-hidden="true"></div>
    <Tooltip label="New session" side="right" class="ui-press grid size-9 place-items-center rounded-xl bg-[#EB5324] text-[#090A0F] shadow-[0_8px_20px_-8px_rgba(235,83,36,0.9)] transition-transform hover:scale-105" onclick={onnew}>
      <Plus class="size-[17px]" />
    </Tooltip>
    <Tooltip label="Command palette" shortcut="⌘K" side="right" class="ui-press grid size-9 place-items-center rounded-xl text-fg-4 transition-colors hover:bg-[#161A27] hover:text-fg-1" onclick={onsearch}>
      <Search class="size-[16px]" />
    </Tooltip>
    <div class="my-1 h-px w-6 bg-white/[0.08]" aria-hidden="true"></div>
    <nav class="flex min-h-0 flex-1 flex-col items-center gap-1" aria-label="Global navigation">
      {#each [...nav, ...twins] as item (item.key)}
        {@render railItem(item)}
      {/each}
    </nav>
  </div>
{:else}
  <nav class="flex h-11 shrink-0 items-center justify-around border-t border-white/[0.07] bg-[#0B0D14] px-2" aria-label="Global navigation">
    {#each nav as item (item.key)}{@render navItem(item)}{/each}
    <span class="h-4 w-px shrink-0 bg-white/[0.08]" aria-hidden="true"></span>
    {#each twins as item (item.key)}{@render navItem(item)}{/each}
  </nav>
{/if}

{#snippet railItem(item: NavItem)}
  {@const Icon = item.icon}
  <Tooltip
    label={item.label}
    side="right"
    current={active === item.activeKey}
    class={cn(
      'ui-press relative grid size-9 place-items-center rounded-xl transition-colors',
      active === item.activeKey
        ? activeTone === 'global'
          ? 'bg-accent-global/12 text-accent-global'
          : 'bg-brand/12 text-brand'
        : 'text-fg-4 hover:bg-[#161A27] hover:text-fg-1'
    )}
    onclick={item.open}
  >
    <Icon class="size-[17px]" />
    {#if active === item.activeKey}
      <span
        class="absolute -left-2 h-5 w-[3px] rounded-r-full {activeTone === 'global'
          ? 'bg-accent-global shadow-[0_0_12px_rgba(96,165,250,0.8)]'
          : 'bg-brand shadow-[0_0_12px_rgba(235,83,36,0.8)]'}"
        aria-hidden="true"
      ></span>
    {/if}
  </Tooltip>
{/snippet}

{#snippet navItem(item: NavItem)}
  {@const Icon = item.icon}
  <Tooltip
    label={item.label}
    current={active === item.activeKey}
    class={cn(
      'ui-press relative grid size-8 place-items-center rounded-lg transition-colors',
      active === item.activeKey
        ? activeTone === 'global'
          ? 'bg-accent-global/12 text-accent-global'
          : 'bg-brand/12 text-brand'
        : 'text-fg-4 hover:bg-[#161A27] hover:text-fg-1'
    )}
    onclick={item.open}
  >
    <Icon class="size-4" />
    {#if active === item.activeKey}
      <span class="absolute bottom-0.5 left-1/2 h-0.5 w-3 -translate-x-1/2 rounded-full {activeTone === 'global' ? 'bg-accent-global' : 'bg-brand'}" aria-hidden="true"></span>
    {/if}
  </Tooltip>
{/snippet}
