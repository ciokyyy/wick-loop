<script lang="ts">
  import type { Project } from '$lib/api/types';
  import { MOTION_CLASS } from '$lib/motion';
  import { cn } from '$lib/utils';
  import Plus from '@lucide/svelte/icons/plus';
  import SettingsMenu from './SettingsMenu.svelte';
  import ProjectSwitcher from './ProjectSwitcher.svelte';

  let {
    projects,
    projectId = null,
    sidebarOpen = false,
    onselectproject,
    onnew,
    onnewproject,
    onproject,
    onsettings,
    onstatus = () => {},
    onproviders,
    onusage,
    onpalette,
    active = ''
  }: {
    projects: Project[];
    projectId?: string | null;
    sidebarOpen?: boolean;
    onselectproject: (id: string) => void;
    onnew: () => void;
    onnewproject: () => void;
    onproject?: () => void;
    onsettings: () => void;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onpalette?: () => void;
    active?: string;
  } = $props();

  const projectOf = (id: string | null) => projects.find((project) => project.id === id);
</script>

<div class="flex min-w-0 flex-1 items-center gap-2.5">
  <ProjectSwitcher {projects} {projectId} class={cn('min-w-0 flex-1', sidebarOpen ? 'lg:hidden' : 'lg:max-w-[240px]')} {onselectproject} {onnewproject} />
  <span class="hidden min-w-0 truncate font-mono text-[12px] text-fg-3 md:block">{projectOf(projectId)?.root ?? ''}</span>
  <button
    type="button"
    class={cn(
      'ui-focus-ring ui-press ml-auto h-9 shrink-0 rounded-lg bg-fg-1 px-3 text-[13px] font-medium text-surface-0 shadow-card transition-colors hover:bg-fg-2 max-sm:grid max-sm:w-9 max-sm:place-items-center max-sm:bg-transparent max-sm:px-0 max-sm:text-fg-2 max-sm:shadow-none max-sm:hover:bg-surface-2 max-sm:hover:text-fg-1',
      sidebarOpen && 'lg:hidden'
    )}
    aria-label="New session"
    onclick={onnew}
  >
    <Plus class="hidden size-4 max-sm:block" />
    <span class="max-sm:hidden">New session</span>
  </button>
  <div class={cn(sidebarOpen ? 'lg:hidden' : 'lg:block')}><SettingsMenu {onsettings} {onproject} projectName={projectOf(projectId)?.name ?? ''} {onstatus} {onproviders} {onusage} {onpalette} {active} /></div>
</div>
