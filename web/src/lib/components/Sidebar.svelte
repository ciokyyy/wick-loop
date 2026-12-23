<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Project } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import Plus from '@lucide/svelte/icons/plus';
  import ProjectSwitcher from './ProjectSwitcher.svelte';
  import NavRail from './NavRail.svelte';
  import Tooltip from './ui/tooltip.svelte';
  import SidebarApps from './SidebarApps.svelte';

  let {
    projects,
    projectId = null,
    collapsed = false,
    active = '',
    ready = true,
    onselectproject,
    onnew,
    onnewproject,
    oncollapse = () => {},
    onsearch = () => {},
    children
  }: {
    projects: Project[];
    projectId?: string | null;
    collapsed?: boolean;
    active?: string;
    ready?: boolean;
    onselectproject: (id: string) => void;
    onnew: () => void;
    onnewproject: () => void;
    oncollapse?: () => void;
    onsearch?: () => void;
    children?: Snippet;
  } = $props();

  const current = $derived(projects.find((project) => project.id === projectId));
  const projectName = $derived(current?.name ?? '');
</script>
<!-- Wide screens only: phones reach the same Sessions through the Project screen. -->
<aside
  class={cn(
    'hidden shrink-0 flex-col overflow-hidden border-r border-white/[0.07] bg-sidebar transition-[width] duration-[300ms] ease-[var(--ease-fluid)] lg:flex',
    collapsed ? 'w-[62px]' : 'w-[276px]'
  )}
  aria-label="Sessions sidebar"
>
  {#if collapsed}
    <NavRail
      collapsed
      {active}
      {projectId}
      {projectName}
      {ready}
      {oncollapse}
      {onnew}
      onproject={() => current && onselectproject(current.id)}
      {onsearch}
    />
  {:else}
    <div class="flex h-[54px] shrink-0 items-center gap-1 border-b border-white/[0.07] px-3">
      <ProjectSwitcher {projects} {projectId} class="min-w-0 flex-1" {onselectproject} {onnewproject} />
      <Tooltip label="New session" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg bg-brand text-brand-fg transition-transform hover:scale-105" onclick={onnew}>
        <Plus class="size-4" />
      </Tooltip>
      <Tooltip label="Hide sidebar" shortcut="⌘B" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-4 transition-colors hover:bg-surface-2 hover:text-fg-1" onclick={oncollapse}>
        <PanelLeftClose class="size-4" />
      </Tooltip>
    </div>
    <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
      {@render children?.()}
    </div>
    <SidebarApps />
    <NavRail {active} {projectId} {ready} />
  {/if}
</aside>
