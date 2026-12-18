<script lang="ts">
  import type { Project, Session, SessionStatus } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import Plus from '@lucide/svelte/icons/plus';
  import SettingsMenu from './SettingsMenu.svelte';
  import ProjectSwitcher from './ProjectSwitcher.svelte';

  let {
    projects,
    projectId = null,
    sessions = [],
    statuses = {},
    sidebarOpen = false,
    settingsOpen = $bindable(false),
    onselectproject,
    onnew,
    onnewproject,
    onproject,
    onsettings,
    oneditor = () => {},
    onissues = () => {},
    onprompts = () => {},
    onskills = () => {},
    onplugins = () => {},
    onstatus = () => {},
    onproviders,
    onusage,
    onpalette,
    active = '',
    editorDisabledReason = '',
    issuesDisabledReason = ''
  }: {
    projects: Project[];
    projectId?: string | null;
    sessions?: Session[];
    statuses?: Record<string, SessionStatus>;
    sidebarOpen?: boolean;
    settingsOpen?: boolean;
    onselectproject: (id: string) => void;
    onnew: () => void;
    onnewproject: () => void;
    onproject?: () => void;
    onsettings: () => void;
    oneditor?: () => void;
    onissues?: () => void;
    onprompts?: () => void;
    onskills?: () => void;
    onplugins?: () => void;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onpalette?: () => void;
    active?: string;
    editorDisabledReason?: string;
    issuesDisabledReason?: string;
  } = $props();

  const projectOf = (id: string | null) => projects.find((project) => project.id === id);
</script>

<div class="flex min-w-0 flex-1 items-center gap-2.5">
  <ProjectSwitcher {projects} {projectId} {sessions} {statuses} class={cn('min-w-0 flex-1', sidebarOpen ? 'lg:hidden' : 'lg:max-w-[240px]')} {onselectproject} {onnewproject} />
  <span class="hidden min-w-0 truncate font-mono text-[11px] text-fg-4 md:block">{projectOf(projectId)?.root ?? ''}</span>
  <button
    type="button"
    class={cn(
      'ui-focus-ring ui-press ml-auto h-8 shrink-0 rounded-full border border-[#FF7A3D]/30 bg-[#FF7A3D] px-3 text-[12px] font-semibold text-[#090A0F] shadow-[0_8px_20px_-10px_rgba(255,122,61,0.9)] transition-colors hover:bg-[#FF8F58] max-sm:grid max-sm:size-11 max-sm:place-items-center max-sm:border-0 max-sm:bg-transparent max-sm:px-0 max-sm:text-fg-2 max-sm:shadow-none max-sm:hover:bg-[#161A27] max-sm:hover:text-fg-1',
      sidebarOpen && 'lg:hidden'
    )}
    aria-label="New session"
    onclick={onnew}
  >
    <Plus class="hidden size-4 max-sm:block" />
    <span class="max-sm:hidden">New session</span>
  </button>
  <div class={cn(sidebarOpen ? 'lg:hidden' : 'lg:block')}>
    <SettingsMenu
      bind:open={settingsOpen}
      {onsettings}
      {onproject}
      {oneditor}
      {onissues}
      {onprompts}
      {onskills}
      {onplugins}
      projectName={projectOf(projectId)?.name ?? ''}
      {onstatus}
      {onproviders}
      {onusage}
      {onpalette}
      {active}
      {editorDisabledReason}
      {issuesDisabledReason}
    />
  </div>
</div>
