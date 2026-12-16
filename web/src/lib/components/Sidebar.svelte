<script lang="ts">
  import type { Component } from 'svelte';
  import type { BuildSummary, Model, Project, Session, SessionStatus } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import Plus from '@lucide/svelte/icons/plus';
  import { slide } from '$lib/motion';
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
    ready = true
  }: {
    projects: Project[];
    projectId?: string | null;
    selectedId?: string | null;
    models?: Model[];
    sessions: Session[];
    statuses: Record<string, SessionStatus>;
    builds?: Map<string, BuildSummary>;
    active?: string;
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
</script>

<!-- Wide screens only: phones reach the same Sessions through the Project screen. -->
<aside
  class="hidden w-[280px] shrink-0 flex-col border-r border-border bg-sidebar lg:flex"
  aria-label="Sessions sidebar"
  in:slide={{ axis: 'x', amount: -12, step: 'emphasis' }}
>
  <div class="flex h-12 shrink-0 items-center gap-1 border-b border-border px-3">
    <ProjectSwitcher {projects} {projectId} class="min-w-0 flex-1" {onselectproject} {onnewproject} />
    <Tooltip
      label="New session"
      class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
      onclick={onnew}
    >
      <Plus class="size-4" />
    </Tooltip>
    <Tooltip
      label="Hide sidebar"
      shortcut="⌘B"
      class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
      onclick={oncollapse}
    >
      <PanelLeftClose class="size-4" />
    </Tooltip>
  </div>
  <div class="min-h-0 flex-1 overflow-y-auto">
    <SessionList compact {projects} {projectId} {selectedId} {models} {sessions} {statuses} {builds} {onselect} {onrename} {ondelete} onpalette={onsearch} />
  </div>
  <nav class="flex h-11 shrink-0 items-center justify-around border-t border-border px-2" aria-label="Global navigation">
    {#each nav as item (item.key)}{@render navItem(item)}{/each}
    <span class="h-4 w-px shrink-0 bg-border" aria-hidden="true"></span>
    {#each twins as item (item.key)}{@render navItem(item)}{/each}
  </nav>
</aside>

{#snippet navItem(item: NavItem)}
  {@const Icon = item.icon}
  <Tooltip
    label={item.label}
    current={active === item.activeKey}
    class={cn(
      'ui-press relative grid size-8 place-items-center rounded-lg transition-colors',
      active === item.activeKey
        ? 'bg-surface-2 text-fg-1'
        : 'text-fg-3 hover:bg-surface-1 hover:text-fg-1'
    )}
    onclick={item.open}
  >
    <Icon class="size-4" />
    {#if active === item.activeKey}
      <span class="absolute bottom-1 left-1/2 h-0.5 w-3 -translate-x-1/2 rounded-full bg-fg-1" aria-hidden="true"></span>
    {/if}
  </Tooltip>
{/snippet}
