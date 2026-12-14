<script lang="ts">
  import type { BuildSummary, Model, Project, Session, SessionStatus } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import { Activity, ChartColumn, PanelLeftClose, Plus, Plug, Settings as SettingsIcon, SlidersHorizontal } from '@lucide/svelte';
  import ProjectSwitcher from './ProjectSwitcher.svelte';
  import SessionList from './SessionList.svelte';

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
    onstatus = () => {},
    onproviders,
    onusage,
    oncollapse = () => {},
    onsearch = () => {}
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
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    oncollapse?: () => void;
    onsearch?: () => void;
  } = $props();

  type NavItem = { key: string; label: string; icon: typeof ChartColumn; open: () => void };
  const nav: NavItem[] = $derived([
    { key: 'usage', label: 'Usage', icon: ChartColumn, open: onusage },
    { key: 'providers', label: 'Providers', icon: Plug, open: onproviders },
    { key: 'status', label: 'Status', icon: Activity, open: onstatus }
  ]);
  const twins: NavItem[] = $derived([
    { key: 'project', label: 'Project settings', icon: SlidersHorizontal, open: onprojectsettings },
    { key: 'settings', label: 'Settings', icon: SettingsIcon, open: onsettings }
  ]);
</script>

<!-- Wide screens only: phones reach the same Sessions through the Project screen. -->
<aside class="hidden w-[280px] shrink-0 flex-col border-r border-border bg-sidebar lg:flex" aria-label="Sessions sidebar">
  <div class="flex h-14 shrink-0 items-center gap-1 border-b border-border px-3">
    <ProjectSwitcher {projects} {projectId} class="min-w-0 flex-1" {onselectproject} {onnewproject} />
    <button
      type="button"
      class="grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
      aria-label="New session"
      title="New session"
      onclick={onnew}
    >
      <Plus class="size-4" />
    </button>
    <button
      type="button"
      class="grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
      aria-label="Hide sidebar"
      title="Hide sidebar (⌘B)"
      onclick={oncollapse}
    >
      <PanelLeftClose class="size-4" />
    </button>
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
  <button
    type="button"
    class={cn(
      'grid size-8 place-items-center rounded-lg transition-colors',
      active === item.key
        ? 'bg-surface-2 text-fg-1'
        : 'text-fg-3 hover:bg-surface-1 hover:text-fg-1'
    )}
    aria-label={item.label}
    title={item.label}
    aria-current={active === item.key ? 'page' : undefined}
    onclick={item.open}
  >
    <Icon class="size-4" />
  </button>
{/snippet}
