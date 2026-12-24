<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Project } from '$lib/api/types';
  import { PROJECT_TABS, type ProjectTab } from '$lib/route';
  import { blockOutgoingLayer, fadeAt, restoreIncomingLayer, viewSwap } from '$lib/motion';
  import McpTools from './McpTools.svelte';
  import CraftApps from './CraftApps.svelte';
  import PluginGate from './PluginGate.svelte';
  import ProjectEnv from './ProjectEnv.svelte';
  import AppSecrets from './AppSecrets.svelte';
  import ProjectGeneral from './ProjectGeneral.svelte';
  import ProjectRules from './ProjectRules.svelte';
  import SettingsShell from './SettingsShell.svelte';
  import SettingsContent from './SettingsContent.svelte';
  import Skills from './Skills.svelte';

  let { project, tab, children, onskillopen = () => {}, onupdate = () => {}, ondelete = async () => {}, onopendesign = () => {}, sessionCount = 0, backHref = null, backLabel = '', hrefBase = null }: {
    project: Project;
    tab: ProjectTab;
    children?: Snippet;
    onskillopen?: (name: string) => void;
    onopendesign?: () => void;
    onupdate?: (project: Project) => void;
    ondelete?: (project: Project) => Promise<void>;
    sessionCount?: number;
    backHref?: string | null;
    backLabel?: string;
    hrefBase?: string | null;
  } = $props();

  let tabDirection = $state<1 | -1>(1);
  let lastTab: ProjectTab | null = null;
  $effect.pre(() => {
    if (!lastTab) { lastTab = tab; return; }
    if (tab === lastTab) return;
    tabDirection = PROJECT_TABS.indexOf(tab) < PROJECT_TABS.indexOf(lastTab) ? -1 : 1;
    lastTab = tab;
  });
</script>

<div class="flex min-h-0 flex-1 flex-col">
  {#if backHref}
    <nav class="flex shrink-0 items-center gap-1.5 border-b border-white/[0.07] px-4 py-2.5 text-[12px] text-fg-3 sm:px-6" aria-label="App breadcrumb">
      <a class="inline-flex items-center gap-1 rounded-md px-1 py-0.5 text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" href={backHref}>← {backLabel || 'App'}</a>
      <span aria-hidden="true">/</span>
      <span class="text-fg-4">Settings</span>
    </nav>
  {/if}
  {#if tab !== 'sessions'}
    <SettingsShell scope="project" {project} {tab} {hrefBase} />
  {/if}
  <div class="ui-mobile-stage grid min-h-0 min-w-0 flex-1">
    {#key tab}
      {#if tab === 'sessions'}
        <div
          class="col-start-1 row-start-1 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
          in:viewSwap|global={{ axis: 'x', direction: tabDirection, step: 'standard' }}
          out:fadeAt|global={{ step: 'exit' }}
          onoutrostart={blockOutgoingLayer}
          onintrostart={restoreIncomingLayer}
        >
          <div class="flex min-h-0 w-full min-w-0 flex-1 flex-col">
            {@render children?.()}
          </div>
        </div>
      {:else}
        <SettingsContent direction={tabDirection}>
          {@render tabPanel()}
        </SettingsContent>
      {/if}
    {/key}
  </div>
</div>

{#snippet tabPanel()}
  {#if tab === 'skills'}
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
  {:else if tab === 'secrets' && project.kind === 'app'}
    {#key project.id}<AppSecrets {project} />{/key}
  {:else}
    <p class="p-6 text-[13px] text-fg-3">Nothing here yet.</p>
  {/if}
{/snippet}
