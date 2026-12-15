<script lang="ts">
  import type { Project } from '$lib/api/types';
  import { projectPath, type ProjectTab } from '$lib/route';
  import { cn } from '$lib/utils';
  import { ChevronLeft } from '@lucide/svelte';
  import '$lib/plugins/builtins';
  import { resolveSlot } from '$lib/plugins/slots.svelte';
  import type { TabSlotItem } from '$lib/plugins/types';

  let { scope, project = null, tab, back = '' }: {
    scope: 'project' | 'global';
    project?: Project | null;
    tab: string;
    back?: string;
  } = $props();

  const items = $derived(resolveSlot(scope === 'project' ? 'project.tabs' : 'settings.tabs'));
  const href = (item: TabSlotItem) =>
    scope === 'project' && project ? projectPath(project.id, item.tabId as ProjectTab) : (item.href ?? `/${item.tabId}`);

  let tabEls: Record<string, HTMLElement> = $state({});
  let bar = $state({ x: 0, width: 0 });
  $effect(() => {
    const el = tabEls[tab];
    if (el) bar = { x: el.offsetLeft, width: el.offsetWidth };
  });
  const activeTabClass = (item: string) =>
    cn(
      'flex min-h-10 min-w-9 items-center justify-center py-3 text-[13px] whitespace-nowrap text-fg-3 transition-colors duration-[var(--dur-instant)] hover:text-fg-1',
      tab === item && 'font-semibold text-fg-1'
    );
</script>

<div class="shrink-0 border-b border-border">
  <div class="mx-auto flex w-full max-w-[720px] items-center gap-2 px-4 pt-3 sm:px-6">
    {#if back}
      <a class="grid size-9 shrink-0 place-items-center rounded-lg text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1 lg:hidden" href={back} aria-label="Back to Sessions" title="Sessions"><ChevronLeft class="size-4" /></a>
    {/if}
    <div class="seg" role="group" aria-label="Settings scope">
      {#if project}
        <a href={projectPath(project.id, 'general')} aria-current={scope === 'project' ? 'page' : undefined}>Project · {project.name}</a>
      {/if}
      <a href="/settings" aria-current={scope === 'global' ? 'page' : undefined}>Global</a>
    </div>
  </div>
  <div class="relative mx-auto flex w-full max-w-[720px] gap-4 overflow-x-auto px-4 pt-1 [mask-image:linear-gradient(to_right,#000_0,#000_calc(100%_-_18px),transparent)] sm:gap-10 sm:px-6" role="tablist" aria-label={scope === 'project' ? 'Project settings' : 'Global settings'}>
    {#each items as item (item.id)}
      <a bind:this={tabEls[item.tabId]} href={href(item)} role="tab" aria-selected={tab === item.tabId} class={activeTabClass(item.tabId)}>
        {item.label}
      </a>
    {/each}
    <span
      class="tab-bar pointer-events-none absolute bottom-0 left-0 h-0.5 bg-fg-1"
      style:transform={`translateX(${bar.x}px)`}
      style:width={`${bar.width}px`}
      aria-hidden="true"
    ></span>
  </div>
</div>

<style>
  .tab-bar {
    transition:
      transform var(--dur-standard) var(--ease-smooth),
      width var(--dur-standard) var(--ease-smooth);
  }
</style>
