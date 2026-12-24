<script lang="ts">
  import type { Project } from '$lib/api/types';
  import { MOTION_CLASS } from '$lib/motion';
  import { projectPath, type ProjectTab } from '$lib/route';
  import { cn } from '$lib/utils';
  import '$lib/plugins/builtins';
  import { resolveSlot } from '$lib/plugins/slots.svelte';
  import type { TabSlotItem } from '$lib/plugins/types';
  import Segmented from './ui/segmented.svelte';

  let { scope, project = null, tab, hrefBase = null }: {
    scope: 'project' | 'global';
    project?: Project | null;
    tab: string;
    hrefBase?: string | null;
  } = $props();

  const items = $derived(
    resolveSlot(scope === 'project' ? 'project.tabs' : 'settings.tabs').filter(
      (item) => !item.appOnly || project?.kind === 'app'
    )
  );
  const href = (item: TabSlotItem) =>
    scope === 'project' && hrefBase
      ? `${hrefBase}/${item.tabId}`
      : scope === 'project' && project
        ? projectPath(project.id, item.tabId as ProjectTab)
        : (item.href ?? `/${item.tabId}`);
  const localHref = $derived(
    scope === 'project' && project
      ? hrefBase
        ? `${hrefBase}/general`
        : projectPath(project.id, 'general')
      : '/settings'
  );

  let tabEls: Record<string, HTMLElement> = $state({});
  let tablistEl: HTMLElement | undefined = $state();
  let bar = $state({ x: 0, width: 0 });
  $effect(() => {
    const current = tab;
    const list = tablistEl;
    const measure = () => {
      const el = tabEls[current];
      if (el) bar = { x: el.offsetLeft, width: el.offsetWidth };
    };
    measure();
    if (!list) return;
    let observer: ResizeObserver | undefined;
    if (typeof ResizeObserver !== 'undefined') {
      observer = new ResizeObserver(measure);
      observer.observe(list);
    }
    let cancelled = false;
    void document.fonts?.ready.then(() => {
      if (!cancelled) measure();
    });
    return () => {
      cancelled = true;
      observer?.disconnect();
    };
  });
  const activeTabClass = (item: string) =>
    cn(
      'flex min-h-11 min-w-11 items-center justify-center py-3 text-[13px] whitespace-nowrap text-fg-3 transition-colors duration-[var(--dur-instant)] hover:text-fg-1',
      tab === item && 'font-semibold text-fg-1'
    );
</script>

<div class="shrink-0 border-b border-border/80 bg-surface-0/60">
  <div class="mx-auto flex w-full max-w-[920px] flex-wrap items-center gap-2 px-4 pt-3 sm:px-6">
    <Segmented
      label="Settings scope"
      value={scope}
      items={[
        ...(project ? [{ value: 'project', label: `Local · ${project.name}`, href: localHref, dot: true }] : []),
        { value: 'global', label: 'Global host', href: '/settings', dot: true }
      ]}
      class="shrink-0 border-border/80 bg-surface-0/80 shadow-[inset_0_1px_2px_rgb(0_0_0/0.35),inset_0_1px_0_rgb(255_255_255/0.04)]"
    />
  </div>
  <div
    bind:this={tablistEl}
    class="relative mx-auto flex w-full max-w-[920px] gap-2 overflow-x-auto px-4 pt-1 [mask-image:linear-gradient(to_right,#000_0,#000_calc(100%_-_20px),transparent)] sm:gap-10 sm:px-6 sm:[mask-image:none]"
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
      class="tab-bar pointer-events-none absolute bottom-0 left-0 h-0.5 bg-brand"
      style:transform={`translateX(${bar.x}px)`}
      style:width={`${bar.width}px`}
      aria-hidden="true"
    ></span>
  </div>
</div>

<style>
  .tab-bar {
    transition:
      transform var(--dur-enter) var(--ease-in-out-quint),
      width var(--dur-enter) var(--ease-in-out-quint);
  }
  @media (prefers-reduced-motion: reduce) {
    .tab-bar {
      transition: none;
    }
  }
</style>
