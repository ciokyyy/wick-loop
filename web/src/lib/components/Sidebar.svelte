<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import type { Project } from '$lib/api/types';
  import { animateDrawerPush, cssTiming, isReducedMotion, readTranslateX } from '$lib/motion';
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
    mainEl = null,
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
    mainEl?: HTMLElement | null;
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
  const SIDEBAR_SHIFT = 214;

  let sidebarPhase = $state<'closed' | 'entering' | 'open' | 'exiting'>(untrack(() => collapsed ? 'closed' : 'open'));
  let shelfEl = $state<HTMLElement | null>(null);
  let railEl = $state<HTMLElement | null>(null);
  let prevCollapsed = untrack(() => collapsed);
  let pushGen = 0;
  let cancelPush: (() => void) | null = null;
  let cancelRail: (() => void) | null = null;

  function stopPush() {
    cancelRail?.();
    cancelRail = null;
    cancelPush?.();
    cancelPush = null;
  }

  $effect(() => {
    const targetCollapsed = collapsed;
    if (targetCollapsed === prevCollapsed) return;
    prevCollapsed = targetCollapsed;
    const targetOpen = !targetCollapsed;
    const inFlight = sidebarPhase === 'entering' || sidebarPhase === 'exiting';
    const shelfFrom = inFlight && shelfEl ? readTranslateX(shelfEl) : (targetOpen ? -SIDEBAR_SHIFT : 0);
    const mainFrom = inFlight && mainEl ? readTranslateX(mainEl) : (targetOpen ? 0 : SIDEBAR_SHIFT);
    stopPush();
    const gen = ++pushGen;
    if (!shelfEl || isReducedMotion()) {
      sidebarPhase = targetOpen ? 'open' : 'closed';
      return;
    }
    sidebarPhase = targetOpen ? 'entering' : 'exiting';
    if (railEl && typeof railEl.animate === 'function') {
      const micro = cssTiming('instant', 120, '', 'linear');
      const railAnim = railEl.animate(
        [{ opacity: targetOpen ? 1 : 0 }, { opacity: targetOpen ? 0 : 1 }],
        { duration: micro.durationMs, easing: micro.easing, fill: 'both' }
      );
      const railTarget = railEl;
      cancelRail = () => {
        railAnim.cancel();
        railTarget.style.opacity = '';
      };
    }
    const timing = targetOpen
      ? cssTiming('standard', 240, '--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)')
      : cssTiming('exit', 170, '--ease-exit', 'cubic-bezier(0.4, 0, 1, 1)');
    const targets = [{ el: shelfEl, fromX: shelfFrom, toX: targetOpen ? 0 : -SIDEBAR_SHIFT }];
    if (mainEl) targets.push({ el: mainEl, fromX: mainFrom, toX: targetOpen ? SIDEBAR_SHIFT : 0 });
    cancelPush = animateDrawerPush(targets, {
      ...timing,
      onSettle: () => {
        if (gen !== pushGen) return;
        cancelRail?.();
        cancelRail = null;
        cancelPush = null;
        sidebarPhase = targetOpen ? 'open' : 'closed';
      }
    });
  });

  $effect(() => () => stopPush());
</script>
<!-- Wide screens only: phones reach the same Sessions through the Project screen. -->
<aside
  class={cn(
    'hidden relative z-20 shrink-0 flex-col overflow-visible border-r border-white/[0.07] bg-sidebar lg:flex',
    sidebarPhase === 'open' ? 'w-[276px]' : 'w-[62px]'
  )}
  aria-label="Sessions sidebar"
>
  <div
    bind:this={railEl}
    class={cn(
      'flex min-h-0 flex-1 flex-col',
      sidebarPhase === 'open' && 'pointer-events-none absolute inset-0 opacity-0',
      sidebarPhase === 'entering' && 'pointer-events-none'
    )}
    aria-hidden={sidebarPhase === 'open' || sidebarPhase === 'entering' ? 'true' : undefined}
    inert={sidebarPhase === 'open' || sidebarPhase === 'entering'}
  >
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
  </div>
  <div
    bind:this={shelfEl}
    data-testid="sidebar-shelf"
    class={cn(
      'flex min-h-0 flex-col bg-sidebar',
      sidebarPhase === 'open'
        ? 'w-full flex-1'
        : 'absolute inset-y-0 left-0 z-20 h-full w-[276px] border-r border-white/[0.07]',
      sidebarPhase === 'exiting' && 'pointer-events-none',
      sidebarPhase === 'closed' && 'pointer-events-none opacity-0'
    )}
    aria-hidden={sidebarPhase === 'closed' || sidebarPhase === 'exiting' ? 'true' : undefined}
    inert={sidebarPhase === 'closed' || sidebarPhase === 'exiting'}
  >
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
  </div>
</aside>
