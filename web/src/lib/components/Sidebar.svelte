<script lang="ts">
  import type { BuildSummary, Model, Project, Session, SessionStatus } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import { Activity, ChartColumn, PanelLeftClose, Plug, Search, Settings as SettingsIcon, SlidersHorizontal } from '@lucide/svelte';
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

  const nav = $derived([
    { key: 'project', label: 'Project settings', icon: SlidersHorizontal, open: onprojectsettings },
    { key: 'usage', label: 'Usage', icon: ChartColumn, open: onusage },
    { key: 'providers', label: 'Providers', icon: Plug, open: onproviders },
    { key: 'status', label: 'Status', icon: Activity, open: onstatus },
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
      aria-label="Hide sidebar"
      title="Hide sidebar (⌘B)"
      onclick={oncollapse}
    >
      <PanelLeftClose class="size-4" />
    </button>
  </div>
  <div class="shrink-0 px-3 pt-3">
    <button
      type="button"
      class="mb-2 flex h-8 w-full items-center gap-2 rounded-lg border border-border bg-surface-1 px-2.5 text-[12.5px] text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
      aria-label="Search Sessions and commands"
      onclick={onsearch}
    >
      <Search class="size-3.5 shrink-0" />
      <span class="flex-1 text-left">Search</span>
      <kbd class="rounded border border-border px-1 py-px font-mono text-[10px] text-fg-4">⌘K</kbd>
    </button>
    <button
      type="button"
      class="flex h-9 w-full items-center justify-center gap-1.5 rounded-lg border border-border bg-surface-2 px-3 text-[13px] font-medium text-fg-2 transition-colors hover:bg-surface-3 hover:text-fg-1"
      aria-label="New session"
      onclick={onnew}
    >
      <svg viewBox="0 0 24 24" class="h-3.5 w-3.5 fill-none stroke-current stroke-2" aria-hidden="true"><path d="M12 5v14" /><path d="M5 12h14" /></svg>
      New session
    </button>
  </div>
  <div class="min-h-0 flex-1 overflow-y-auto">
    <SessionList compact {projects} {projectId} {selectedId} {models} {sessions} {statuses} {builds} {onselect} {onrename} {ondelete} />
  </div>
  <nav class="shrink-0 border-t border-border p-2" aria-label="Global navigation">
    {#each nav as item (item.key)}
      {@const Icon = item.icon}
      <button
        type="button"
        class={cn(
          'flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-[13px] transition-colors',
          active === item.key
            ? 'bg-surface-2 font-medium text-fg-1'
            : 'text-fg-3 hover:bg-surface-1 hover:text-fg-1'
        )}
        aria-current={active === item.key ? 'page' : undefined}
        onclick={item.open}
      >
        <Icon class="size-4 shrink-0" />
        {item.label}
      </button>
    {/each}
  </nav>
</aside>
