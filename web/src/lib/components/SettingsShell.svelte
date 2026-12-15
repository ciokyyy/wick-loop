<script lang="ts">
  import type { Project } from '$lib/api/types';
  import { MOTION_CLASS } from '$lib/motion';
  import { projectPath, type ProjectTab } from '$lib/route';
  import { cn } from '$lib/utils';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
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
  const scopeClass = (active: boolean) =>
    cn(
      'inline-flex max-w-[180px] items-center truncate rounded-[10px] px-2.5 py-1.5 text-[12px] font-medium transition-[background-color,color,box-shadow] duration-[var(--dur-standard)] sm:max-w-none',
      active
        ? 'bg-surface-3 text-fg-1 shadow-[inset_0_1px_0_rgb(255_255_255/0.1),0_1px_2px_rgb(0_0_0/0.35)]'
        : 'text-fg-3 hover:text-fg-1',
      MOTION_CLASS.press
    );
</script>

<div class="shrink-0 border-b border-border/80 bg-surface-0/60">
  <div class="mx-auto flex w-full max-w-[720px] items-center gap-2 px-4 pt-3 sm:px-6">
    {#if back}
      <a
        class={cn(
          'grid size-9 shrink-0 place-items-center rounded-xl border border-border/70 bg-surface-1/70 text-fg-2 transition-colors duration-[var(--dur-instant)] hover:border-border-strong hover:bg-surface-2 hover:text-fg-1',
          MOTION_CLASS.press
        )}
        href={back}
        aria-label="Back to Sessions"
        title="Sessions"
      ><ChevronLeft class="size-4" /></a>
    {/if}
    <div
      class="inline-flex shrink-0 items-center gap-0.5 rounded-xl border border-border/80 bg-surface-0/80 p-0.5 shadow-[inset_0_1px_2px_rgb(0_0_0/0.35),inset_0_1px_0_rgb(255_255_255/0.04)]"
      role="group"
      aria-label="Settings scope"
    >
      {#if project}
        <a
          class={scopeClass(scope === 'project')}
          href={projectPath(project.id, 'general')}
          aria-current={scope === 'project' ? 'page' : undefined}
        >Project · {project.name}</a>
      {/if}
      <a
        class={scopeClass(scope === 'global')}
        href="/settings"
        aria-current={scope === 'global' ? 'page' : undefined}
      >Global</a>
    </div>
  </div>
  <div
    class="relative mx-auto flex w-full max-w-[720px] gap-4 overflow-x-auto px-4 pt-1 [mask-image:linear-gradient(to_right,#000_0,#000_calc(100%_-_20px),transparent)] sm:gap-10 sm:px-6 sm:[mask-image:none]"
    role="tablist"
    aria-label={scope === 'project' ? 'Project settings' : 'Global settings'}
  >
    {#each items as item (item.id)}
      <a
        bind:this={tabEls[item.tabId]}
        href={href(item)}
        role="tab"
        aria-selected={tab === item.tabId}
        aria-current={tab === item.tabId ? 'page' : undefined}
        class={cn(activeTabClass(item.tabId), MOTION_CLASS.press)}
      >
        {item.label}
      </a>
    {/each}
    <span
      class="tab-bar pointer-events-none absolute bottom-0 left-0 h-0.5 bg-fg-1 shadow-[0_0_10px_rgb(255_255_255/0.25)]"
      style:transform={`translateX(${bar.x}px)`}
      style:width={`${bar.width}px`}
      aria-hidden="true"
    ></span>
  </div>
</div>

<style>
  .tab-bar {
    transition:
      transform var(--dur-emphasis) var(--ease-out-expo),
      width var(--dur-emphasis) var(--ease-out-expo);
  }
</style>
