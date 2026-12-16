<script lang="ts">
  import type { Component } from 'svelte';
  import type { BuildSummary, Model, Project, Session, SessionStatus } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import '$lib/plugins/builtins';
  import { resolveSlot } from '$lib/plugins/slots.svelte';
  import { resolveIcon, type SidebarNavItem } from '$lib/plugins/types';
  import ProjectSwitcher from './ProjectSwitcher.svelte';
  import SessionList from './SessionList.svelte';
  import Tooltip from './ui/tooltip.svelte';

  let {
    projects,
    projectId = null,
    selectedId = null,
    models = [],
    sessions,
    statuses,
    builds = new Map<string, BuildSummary>(),
    active = '',
    collapsed = false,
    onselect,
    onrename,
    ondelete,
    onselectproject,
    onnew,
    onnewproject,
    onprojectsettings,
    onsettings,
    ondesign = () => {},
    onstatus = () => {},
    onproviders,
    onusage,
    onnavigate = undefined,
    oncollapse = () => {},
    onsearch = () => {},
    ready = true,
    hasMore = false,
    loadingMore = false,
    totalCount = null,
    onloadmore = undefined,
    onfilterchange = undefined
  }: {
    projects: Project[];
    projectId?: string | null;
    selectedId?: string | null;
    models?: Model[];
    sessions: Session[];
    statuses: Record<string, SessionStatus>;
    builds?: Map<string, BuildSummary>;
    active?: string;
    collapsed?: boolean;
    onselect: (id: string) => void;
    onrename: (session: Session, title: string) => void;
    ondelete: (session: Session) => void;
    onselectproject: (id: string) => void;
    onnew: () => void;
    onnewproject: () => void;
    onprojectsettings: () => void;
    onsettings: () => void;
    ondesign?: () => void;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onnavigate?: (href: string) => void;
    oncollapse?: () => void;
    onsearch?: () => void;
    ready?: boolean;
    hasMore?: boolean;
    loadingMore?: boolean;
    totalCount?: number | null;
    onloadmore?: () => void;
    onfilterchange?: (next: { q: string; sinceMs?: number; activeOnly?: boolean }) => void;
  } = $props();
  type NavItem = { key: string; label: string; icon: Component; open: () => void; activeKey: string };
  const ACTIVE_KEY: Record<string, string> = {
    'core.sidebar.usage': 'usage',
    'core.sidebar.providers': 'providers',
    'core.sidebar.status': 'status',
    'core.sidebar.design': 'design',
    'core.sidebar.project': 'project',
    'core.sidebar.settings': 'settings'
  };

  function openItem(item: SidebarNavItem) {
    if (item.id === 'core.sidebar.usage') return onusage();
    if (item.id === 'core.sidebar.providers') return onproviders();
    if (item.id === 'core.sidebar.status') return onstatus();
    if (item.id === 'core.sidebar.design') return ondesign();
    if (item.id === 'core.sidebar.project') return onprojectsettings();
    if (item.id === 'core.sidebar.settings') return onsettings();
    if (item.open) return item.open();
    if (!item.href) return;
    const href = item.href(projectId);
    if (onnavigate) onnavigate(href);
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
        activeKey: ACTIVE_KEY[item.id] ?? item.view ?? item.id
      }))
  );
  const nav: NavItem[] = $derived(items.filter((item) => item.key !== 'core.sidebar.project' && item.key !== 'core.sidebar.settings'));
  const twins: NavItem[] = $derived(items.filter((item) => item.key === 'core.sidebar.project' || item.key === 'core.sidebar.settings'));
  const current = $derived(projects.find((project) => project.id === projectId));
  const GLOBAL_ROUTES = new Set(['settings', 'providers', 'usage', 'status', 'plugins', 'prompts']);
  const activeTone = $derived(GLOBAL_ROUTES.has(active) ? 'global' : 'local');
</script>

<!-- Wide screens only: phones reach the same Sessions through the Project screen. -->
<aside
  class={cn(
    'hidden shrink-0 flex-col overflow-hidden border-r border-white/[0.07] bg-[#0B0D14] transition-[width] duration-[300ms] ease-[var(--ease-fluid)] lg:flex',
    collapsed ? 'w-[62px]' : 'w-[276px]'
  )}
  aria-label="Sessions sidebar"
>
  {#if collapsed}
    <div class="flex min-h-0 flex-1 flex-col items-center gap-1 px-2 py-2.5">
      <Tooltip label="Show sidebar" shortcut="⌘B" side="right" class="ui-press grid size-9 place-items-center rounded-xl text-fg-4 transition-colors hover:bg-[#161A27] hover:text-fg-1" onclick={oncollapse}>
        <PanelLeftOpen class="size-[17px]" />
      </Tooltip>
      <Tooltip label={current?.name ?? 'Project'} side="right" class="mt-1 grid size-9 place-items-center rounded-xl border border-white/10 bg-[#161A27] font-display text-[13px] font-semibold text-[#FFB37A]" onclick={() => current && onselectproject(current.id)}>
        {current?.name.charAt(0).toUpperCase() ?? 'W'}
      </Tooltip>
      <div class="my-1 h-px w-6 bg-white/[0.08]" aria-hidden="true"></div>
      <Tooltip label="New session" side="right" class="ui-press grid size-9 place-items-center rounded-xl bg-[#FF7A3D] text-[#090A0F] shadow-[0_8px_20px_-8px_rgba(255,122,61,0.9)] transition-transform hover:scale-105" onclick={onnew}>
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
    <div class="flex h-[54px] shrink-0 items-center gap-1 border-b border-white/[0.07] px-3">
      <ProjectSwitcher {projects} {projectId} class="min-w-0 flex-1" {onselectproject} {onnewproject} />
      <Tooltip label="New session" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg bg-[#FF7A3D] text-[#090A0F] transition-transform hover:scale-105" onclick={onnew}>
        <Plus class="size-4" />
      </Tooltip>
      <Tooltip label="Hide sidebar" shortcut="⌘B" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-4 transition-colors hover:bg-[#161A27] hover:text-fg-1" onclick={oncollapse}>
        <PanelLeftClose class="size-4" />
      </Tooltip>
    </div>
    <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
      <SessionList compact {projects} {projectId} {selectedId} {models} {sessions} {statuses} {builds} {onselect} {onrename} {ondelete} onpalette={onsearch} {hasMore} {loadingMore} {totalCount} {onloadmore} {onfilterchange} />
    </div>
    <nav class="flex h-11 shrink-0 items-center justify-around border-t border-white/[0.07] bg-[#0B0D14] px-2" aria-label="Global navigation">
      {#each nav as item (item.key)}{@render navItem(item)}{/each}
      <span class="h-4 w-px shrink-0 bg-white/[0.08]" aria-hidden="true"></span>
      {#each twins as item (item.key)}{@render navItem(item)}{/each}
    </nav>
  {/if}
</aside>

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
          : 'bg-brand shadow-[0_0_12px_rgba(255,122,61,0.8)]'}"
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
