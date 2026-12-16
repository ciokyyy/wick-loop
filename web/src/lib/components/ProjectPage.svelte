<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Project } from '$lib/api/types';
  import { projectPath, type ProjectTab } from '$lib/route';
  import { rise, viewSwap } from '$lib/motion';
  import McpTools from './McpTools.svelte';
  import CraftApps from './CraftApps.svelte';
  import PluginGate from './PluginGate.svelte';
  import ProjectEnv from './ProjectEnv.svelte';
  import ProjectGeneral from './ProjectGeneral.svelte';
  import ProjectRules from './ProjectRules.svelte';
  import SettingsShell from './SettingsShell.svelte';
  import Skills from './Skills.svelte';

  let { project, tab, children, onskillopen = () => {}, onupdate = () => {}, ondelete = async () => {}, onopendesign = () => {}, sessionCount = 0 }: {
    project: Project;
    tab: ProjectTab;
    children?: Snippet;
    onskillopen?: (name: string) => void;
    onopendesign?: () => void;
    onupdate?: (project: Project) => void;
    ondelete?: (project: Project) => Promise<void>;
    sessionCount?: number;
  } = $props();
</script>

<div class="flex min-h-0 flex-1 flex-col">
  {#if tab !== 'sessions'}
    <SettingsShell scope="project" {project} {tab} back={projectPath(project.id, 'sessions')} />
  {/if}
  {#key tab}
    {#if tab === 'sessions'}
      <div class="flex min-h-0 flex-1 flex-col overflow-hidden" in:viewSwap={{ step: 'standard' }}>
        <div class="flex min-h-0 w-full min-w-0 flex-1 flex-col">
          {@render children?.()}
        </div>
      </div>
    {:else}
      <div class="flex min-h-0 flex-1 flex-col overflow-y-auto" in:viewSwap={{ step: 'standard' }}>
        <div class="mx-auto flex min-h-0 w-full min-w-0 max-w-[920px] flex-1 flex-col pb-4" in:rise={{ amount: 5, delay: 20 }}>
          {@render tabPanel()}
        </div>
      </div>
    {/if}
  {/key}
</div>

{#snippet tabPanel()}
  {#if tab === 'sessions'}
    {@render children?.()}
  {:else if tab === 'skills'}
    <PluginGate scope="local" pluginId="plugin.skills" title="Skills are disabled" description="Enable plugin.skills in Plugins to view skills.">
      <Skills projectId={project.id} onopen={onskillopen} />
    </PluginGate>
  {:else if tab === 'general'}
    {#key project.id}<ProjectGeneral {project} {onupdate} {ondelete} {sessionCount} />{/key}
  {:else if tab === 'rules'}
    {#key project.id}<ProjectRules {project} />{/key}
  {:else if tab === 'mcp'}
    {#key project.id}
      <div class="shrink-0 px-4 pt-4 sm:px-6 sm:pt-6">
        <PluginGate scope="local" pluginId="plugin.craft" title="Craft apps are disabled" description="Enable plugin.craft in Plugins to configure Craft apps.">
          <CraftApps {project} {onupdate} {onopendesign} />
        </PluginGate>
      </div>
      <McpTools {project} {onupdate} />
    {/key}
  {:else if tab === 'env'}
    {#key project.id}<ProjectEnv {project} />{/key}
  {:else}
    <p class="p-6 text-[13px] text-fg-3">Nothing here yet.</p>
  {/if}
{/snippet}
