<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import type { ComposerContextInput, HostApiExtras } from '$lib/plugins/hostApi';
  import { parsePanelPercent, resolveIcon, type RightPanelItem } from '$lib/plugins/types';
  import type { ContextBreakdown, SessionStatus } from '$lib/api/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { Resizable, ResizableHandle, ResizablePanel } from '@ui-sdk/svelte/resizable';
  import PluginMount from './PluginMount.svelte';
  import Select from './Select.svelte';
  import Segmented from './ui/segmented.svelte';
  import ContextDetails from './ContextDetails.svelte';
  import SessionFilesPanel from './SessionFilesPanel.svelte';
  import SpecView from './SpecView.svelte';
  import CacheView from './CacheView.svelte';
  import SessionHub from './SessionHub.svelte';
  import { Drawer, DrawerBackdrop, DrawerContent } from '@ui-sdk/svelte/drawer';
  import { animateDrawerPush, blockOutgoingLayer, cssTiming, fadeAt, isReducedMotion, readTranslateX, restoreIncomingLayer, viewSwap } from '$lib/motion';
  import { pushOverlay } from '$lib/overlayStack.svelte';

  let {
    open = $bindable(false),
    panels = [],
    activeId = $bindable<string | null>(null),
    sessionId = null,
    projectId = null,
    projectName = '',
    status = 'idle',
    used = null,
    contextSize = 0,
    breakdown = null,
    provider = null,
    working = false,
    oncache,
    hostApiOptions = {},
    onclose,
    onreload,
    onaddcontext,
    onremovecontext,
    onnavigate,
    onproject,
    onnew,
    onpalette,
    registerback,
    children
  }: {
    open?: boolean;
    panels?: RightPanelItem[];
    activeId?: string | null;
    sessionId?: string | null;
    projectId?: string | null;
    projectName?: string;
    status?: SessionStatus;
    used?: number | null;
    contextSize?: number;
    breakdown?: ContextBreakdown | null;
    provider?: string | null;
    working?: boolean;
    oncache?: () => void;
    hostApiOptions?: HostApiExtras;
    onclose?: (pluginId: string) => void;
    onreload?: (pluginId: string) => void;
    onaddcontext?: (pluginId: string, chip: ComposerContextInput) => void;
    onremovecontext?: (pluginId: string, id: string) => void;
    onnavigate?: (view: NavView) => void;
    onproject?: () => void;
    onnew?: () => void;
    onpalette?: () => void;
    registerback?: (handler: (() => void) | null) => void;
    children: Snippet;
  } = $props();
  type NavView = 'prompts' | 'skills' | 'plugins' | 'settings' | 'providers' | 'usage' | 'status';
  type WickslateOpenDetail = { projectId?: string; page?: string; board?: string };
  const WIDTH_KEY = 'wick:right-panel-width';
  const MIN_WIDTH = 320;
  const CORE_TABS = [
    { id: 'core.context', title: 'Context' },
    { id: 'core.files', title: 'Files' },
    { id: 'core.spec', title: 'Spec' },
    { id: 'core.cache', title: 'Cache' }
  ];
  let splitEl = $state<HTMLElement | null>(null);
  let mainContentEl = $state<HTMLElement | null>(null);
  let panelSlideEl = $state<HTMLElement | null>(null);
  const stored = readStoredWidth();
  let width = $state(stored ?? 420);
  let userSized = $state(stored !== null);
  let viewportWidth = $state(typeof window === 'undefined' ? 1200 : window.innerWidth);
  let containerWidth = $state(0);
  let layout = $state<number[]>([100]);
  let syncedKey = '';
  let pushGen = 0;
  let cancelPush: (() => void) | null = null;
  let pendingPush: { gen: number; targetOpen: boolean; fromPanelX: number; fromMainX: number; targetWidth: number } | null = null;
  let mobileMounted = $state<Record<string, boolean>>({});
  let mobileStageEl = $state<HTMLElement | null>(null);
  let mobilePaneKey = '';
  let mobileSlideGen = 0;
  let mobileSlideAnims: Animation[] = [];
  let panelBack = $state<{ panelId: string; handler: () => boolean } | null>(null);
  let pendingEditor: { projectId: string; page: string; board: string } | null = null;
  let readyEditorKey = '';
  let forwardingEditor = false;

  function readStoredWidth(): number | null {
    try {
      if (typeof localStorage === 'undefined') return null;
      const raw = localStorage.getItem(WIDTH_KEY);
      if (!raw) return null;
      const parsed = Number(raw);
      return Number.isFinite(parsed) ? parsed : null;
    } catch {
      return null;
    }
  }

  function panelPluginId(panel: RightPanelItem): string {
    return panel.externalPluginId ?? panel.pluginId;
  }

  const HUB = 'core.hub';
  const coreMode = $derived(Boolean(sessionId));
  const tabs = $derived.by(() => {
    if (!coreMode) return panels.map((panel) => ({ id: panel.id, title: panel.title, panel }));
    const list: { id: string; title: string; panel?: RightPanelItem }[] = CORE_TABS.filter((tab) => {
      if (tab.id === 'core.spec') return pluginStore.isEnabled('plugin.spec');
      if (tab.id === 'core.cache') return pluginStore.isEnabled('plugin.cache');
      return true;
    });
    for (const panel of panels) list.push({ id: panel.id, title: panel.title, panel });
    return list;
  });
  const hubTabs = $derived(
    tabs.map((tab) => ({
      id: tab.id,
      title: tab.title,
      panel: tab.panel
        ? { icon: resolveIcon(tab.panel.icon), externalPluginId: tab.panel.externalPluginId }
        : undefined
    }))
  );
  const active = $derived(panels.find((panel) => panel.id === activeId) ?? panels[0] ?? null);
  const hubTab = { id: HUB, title: 'Menu' };
  const activeTab = $derived<{ id: string; title: string; panel?: RightPanelItem } | null>(
    coreMode
      ? !activeId || activeId === HUB
        ? hubTab
        : tabs.find((tab) => tab.id === activeId) ?? (activeId.startsWith('core.') ? hubTab : null)
      : active
        ? { id: active.id, title: active.title, panel: active }
        : null
  );
  let tabDirection = $state<1 | -1>(1);
  let lastTabId = '';
  $effect.pre(() => {
    const id = activeTab?.id ?? '';
    if (!id) return;
    if (!lastTabId) { lastTabId = id; return; }
    if (id === lastTabId) return;
    const order = [HUB, ...tabs.map((tab) => tab.id)];
    const prev = order.indexOf(lastTabId);
    const next = order.indexOf(id);
    tabDirection = prev > -1 && next > -1 && next < prev ? -1 : 1;
    lastTabId = id;
  });
  const activeExternal = $derived(activeTab?.panel ?? (coreMode ? undefined : active ?? undefined));
  const activeTitle = $derived(activeTab?.title ?? '');
  const activePluginId = $derived(
    coreMode ? (activeTab?.panel ? panelPluginId(activeTab.panel) : 'core') : active ? panelPluginId(active) : ''
  );
  function panelGeneration(panel?: RightPanelItem) {
    return panel?.externalPluginId
      ? pluginStore.plugins.find((plugin) => plugin.id === panel.externalPluginId)?.generation ?? 0
      : 0;
  }
  const generation = $derived(panelGeneration(activeExternal));
  const compact = $derived(viewportWidth <= 900);
  const totalWidth = $derived(containerWidth || viewportWidth || 1200);
  const mobilePanels = $derived(panels.filter((panel) => panel.mobile === 'tab'));
  const mobileTabMode = $derived(compact && mobilePanels.length > 0);
  const visibleMobilePanel = $derived(
    mobileTabMode && open && activeId ? mobilePanels.find((panel) => panel.id === activeId) ?? null : null
  );
  const compactSheetOpen = $derived(
    Boolean(open && activeTab && compact && (!mobileTabMode || activeTab.panel?.mobile !== 'tab'))
  );

  $effect(() => {
    if (!compactSheetOpen) return;
    return pushOverlay(closePanel);
  });
  const mobileTargetKey = $derived(mobileTabMode ? (visibleMobilePanel?.id ?? 'session') : '');

  function findMobilePane(stage: HTMLElement, key: string) {
    for (const el of stage.querySelectorAll<HTMLElement>('[data-mobile-pane]')) {
      if (el.dataset.mobilePane === key) return el;
    }
    return null;
  }

  function mobilePaneIndex(key: string) {
    if (key === 'session') return 0;
    const index = mobilePanels.findIndex((panel) => panel.id === key);
    return index >= 0 ? index + 1 : 0;
  }

  function stopMobileSlide() {
    mobileSlideGen += 1;
    for (const anim of mobileSlideAnims) {
      anim.onfinish = null;
      anim.cancel();
    }
    mobileSlideAnims = [];
  }

  function settleMobileStage(stage: HTMLElement, targetKey: string) {
    for (const el of stage.querySelectorAll<HTMLElement>('[data-mobile-pane]')) {
      el.style.visibility = el.dataset.mobilePane === targetKey ? 'visible' : 'hidden';
      el.style.removeProperty('will-change');
    }
  }

  $effect(() => {
    const stage = mobileStageEl;
    const targetKey = mobileTargetKey;
    if (!stage || !targetKey) {
      stopMobileSlide();
      mobilePaneKey = '';
      return;
    }
    const prevKey = mobilePaneKey;
    if (prevKey === targetKey) return;
    mobilePaneKey = targetKey;
    stopMobileSlide();
    const prevEl = prevKey ? findMobilePane(stage, prevKey) : null;
    const nextEl = findMobilePane(stage, targetKey);
    if (!prevKey || !prevEl || !nextEl || !nextEl.animate || isReducedMotion()) {
      settleMobileStage(stage, targetKey);
      return;
    }
    const gen = mobileSlideGen;
    for (const el of stage.querySelectorAll<HTMLElement>('[data-mobile-pane]')) {
      const visible = el === nextEl || el === prevEl;
      el.style.visibility = visible ? 'visible' : 'hidden';
      if (visible) el.style.willChange = 'transform, opacity';
      else el.style.removeProperty('will-change');
    }
    const direction = mobilePaneIndex(targetKey) >= mobilePaneIndex(prevKey) ? 1 : -1;
    const enter = cssTiming('standard', 240, '--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)');
    const exit = cssTiming('exit', 170, '--ease-exit', 'cubic-bezier(0.4, 0, 1, 1)');
    const incoming = nextEl.animate(
      [
        { transform: `translateX(${direction * 24}px)`, opacity: 0 },
        { transform: 'translateX(0px)', opacity: 1 }
      ],
      { duration: enter.durationMs, easing: enter.easing, fill: 'both' }
    );
    const outgoing = prevEl.animate(
      [
        { transform: 'translateX(0px)', opacity: 1 },
        { transform: `translateX(${-direction * 24}px)`, opacity: 0 }
      ],
      { duration: exit.durationMs, easing: exit.easing, fill: 'both' }
    );
    mobileSlideAnims = [incoming, outgoing];
    incoming.onfinish = () => {
      if (gen !== mobileSlideGen) return;
      stopMobileSlide();
      settleMobileStage(stage, targetKey);
    };
  });

  $effect(() => () => stopMobileSlide());

  function clampPercent(pct: number, total: number) {
    const minPct = (MIN_WIDTH / total) * 100;
    const maxPct = Math.max(minPct, 60);
    return Math.min(Math.max(pct, minPct), maxPct);
  }

  $effect(() => {
    const el = splitEl;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const measure = (entries?: ResizeObserverEntry[]) => {
      containerWidth = el.getBoundingClientRect().width || entries?.[0]?.contentRect.width || 0;
    };
    const observer = new ResizeObserver((entries) => measure(entries));
    observer.observe(el);
    measure();
    return () => observer.disconnect();
  });

  $effect(() => {
    const panel = visibleMobilePanel;
    if (panel && !mobileMounted[panel.id]) mobileMounted[panel.id] = true;
  });

  $effect(() => {
    const panel = active;
    if (!panel || userSized) return;
    const total = totalWidth;
    if (typeof panel.defaultWidth === 'number') {
      width = panel.defaultWidth;
      return;
    }
    const pct = parsePanelPercent(panel.defaultWidth);
    if (pct !== null) width = (clampPercent(pct, total) / 100) * total;
  });

  let panelPhase = $state<'closed' | 'entering' | 'open' | 'exiting'>(untrack(() => open && activeTab && !compact ? 'open' : 'closed'));
  let exitingWidth = $state(untrack(() => width));
  let prevCompact = untrack(() => compact);
  let prevPanelOpen = untrack(() => open && Boolean(activeTab) && !compact);
  const desktopMounted = $derived((open || panelPhase !== 'closed') && Boolean(activeTab) && !compact);
  const desktopPanelWidth = $derived(
    panelPhase === 'exiting'
      ? exitingWidth
      : Math.round(Math.min(Math.max(width, MIN_WIDTH), Math.max(MIN_WIDTH, 0.6 * totalWidth)))
  );

  function stopPush() {
    pendingPush = null;
    cancelPush?.();
    cancelPush = null;
  }

  function settleActivePush() {
    if (panelPhase !== 'entering' && panelPhase !== 'exiting') return;
    ++pushGen;
    stopPush();
    const wantOpen = open && Boolean(activeTab) && !compact;
    prevPanelOpen = wantOpen;
    panelPhase = wantOpen ? 'open' : 'closed';
  }

  function runDesktopPush(gen: number, targetOpen: boolean, fromPanelX: number, fromMainX: number, targetWidth: number) {
    if (!panelSlideEl || isReducedMotion()) {
      if (gen === pushGen) panelPhase = targetOpen ? 'open' : 'closed';
      return;
    }
    const timing = targetOpen
      ? cssTiming('standard', 240, '--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)')
      : cssTiming('exit', 170, '--ease-exit', 'cubic-bezier(0.4, 0, 1, 1)');
    const mainShift = Math.round(targetWidth / 2);
    const targets = [{ el: panelSlideEl, fromX: fromPanelX, toX: targetOpen ? 0 : targetWidth }];
    if (mainContentEl) targets.push({ el: mainContentEl, fromX: fromMainX, toX: targetOpen ? -mainShift : 0 });
    cancelPush = animateDrawerPush(targets, {
      ...timing,
      onSettle: () => {
        if (gen !== pushGen) return;
        cancelPush = null;
        panelPhase = targetOpen ? 'open' : 'closed';
      }
    });
  }

  $effect(() => {
    const isCompact = compact;
    const wantOpen = open && Boolean(activeTab) && !isCompact;
    if (isCompact !== prevCompact) {
      prevCompact = isCompact;
      ++pushGen;
      stopPush();
      prevPanelOpen = wantOpen;
      panelPhase = wantOpen ? 'open' : 'closed';
      return;
    }
    if (wantOpen === prevPanelOpen) return;
    prevPanelOpen = wantOpen;
    if (!activeTab || isReducedMotion()) {
      ++pushGen;
      stopPush();
      panelPhase = wantOpen ? 'open' : 'closed';
      return;
    }
    const inFlight = panelPhase === 'entering' || panelPhase === 'exiting';
    const targetWidth = Math.round(Math.min(Math.max(width, MIN_WIDTH), Math.max(MIN_WIDTH, 0.6 * totalWidth)));
    const fromPanelX = inFlight && panelSlideEl ? readTranslateX(panelSlideEl) : (wantOpen ? targetWidth : 0);
    const fromMainX = inFlight && mainContentEl ? readTranslateX(mainContentEl) : (wantOpen ? 0 : -Math.round(targetWidth / 2));
    stopPush();
    const gen = ++pushGen;
    if (!wantOpen) exitingWidth = targetWidth;
    panelPhase = wantOpen ? 'entering' : 'exiting';
    if (panelSlideEl) {
      runDesktopPush(gen, wantOpen, fromPanelX, fromMainX, targetWidth);
    } else {
      pendingPush = { gen, targetOpen: wantOpen, fromPanelX, fromMainX, targetWidth };
    }
  });

  $effect(() => {
    const next = pendingPush;
    if (!next || !panelSlideEl) return;
    pendingPush = null;
    if (next.gen !== pushGen) return;
    runDesktopPush(next.gen, next.targetOpen, next.fromPanelX, next.fromMainX, next.targetWidth);
  });

  $effect(() => () => {
    ++pushGen;
    stopPush();
  });

  $effect(() => {
    const count = desktopMounted ? 2 : 1;
    const total = totalWidth;
    const key = `${count}:${panelPhase}:${activeTab?.id ?? ''}:${active?.defaultWidth ?? ''}:${total}`;
    if (key === syncedKey) return;
    syncedKey = key;
    if (!desktopMounted) {
      layout = [100];
      return;
    }
    if (panelPhase === 'entering' || panelPhase === 'exiting') {
      layout = [100, 0];
      return;
    }
    const pct = clampPercent((width / total) * 100, total);
    layout = [100 - pct, pct];
  });

  function persistLayout(next: number[]) {
    if (panelPhase !== 'open' || next.length < 2 || !splitEl) return;
    const total = splitEl.getBoundingClientRect().width || viewportWidth;
    if (!total) return;
    const nextWidth = Math.round((next[1] / 100) * total);
    const clamped = Math.min(Math.max(nextWidth, MIN_WIDTH), Math.max(MIN_WIDTH, 0.6 * total));
    width = clamped;
    userSized = true;
    try {
      if (typeof localStorage !== 'undefined') localStorage.setItem(WIDTH_KEY, String(clamped));
    } catch (error) {
      console.warn('Failed to persist right panel width', error);
    }
  }

  function closePanel() {
    if (!open) return;
    open = false;
    onclose?.(activePluginId);
  }

  function onResize() {
    viewportWidth = window.innerWidth;
  }

  function onWindowKey(event: KeyboardEvent) {
    if (event.key === 'Escape' && open && !compactSheetOpen) {
      event.preventDefault();
      closePanel();
    }
  }

  function choosePanel(next: string) {
    activeId = next;
  }

  function setPanelBack(panelId: string, handler: (() => boolean) | null) {
    if (handler) panelBack = { panelId, handler };
  }

  function back() {
    const registered = panelBack;
    if (registered && registered.panelId === activeTab?.id && registered.handler()) return;
    if (!activeId || activeId === HUB) closePanel();
    else activeId = HUB;
  }

  $effect(() => {
    if (!registerback) return;
    registerback(back);
    return () => registerback(null);
  });

  $effect(() => {
    window.addEventListener('wick:open-wickslate', onOpenWickslate);
    return () => window.removeEventListener('wick:open-wickslate', onOpenWickslate);
  });

  function onOpenWickslate(event: Event) {
    if (forwardingEditor) return;
    const detail = (event as CustomEvent<WickslateOpenDetail>).detail;
    const page = typeof detail?.page === 'string' ? detail.page : '';
    const board = typeof detail?.board === 'string' ? detail.board : '';
    if (!page || !board) return;
    const requestedProject = typeof detail?.projectId === 'string' ? detail.projectId : '';
    if (projectId && requestedProject && requestedProject !== projectId) return;
    const editor = panels.find((panel) => panel.externalPluginId === 'wickslate');
    if (!editor) return;
    activeId = editor.id;
    open = true;
    if (readyEditorKey === panelMountKey(editor)) {
      pendingEditor = null;
      return;
    }
    pendingEditor = { projectId: requestedProject || projectId || '', page, board };
  }

  function panelMountKey(panel: RightPanelItem) {
    return `${panel.id}:${projectId ?? ''}:${panelGeneration(panel)}`;
  }

  function flushPendingEditor() {
    if (!pendingEditor) return;
    const editor = panels.find((panel) => panel.externalPluginId === 'wickslate');
    if (!editor || readyEditorKey !== panelMountKey(editor)) return;
    const detail = pendingEditor;
    pendingEditor = null;
    forwardingEditor = true;
    window.dispatchEvent(new CustomEvent('wick:open-wickslate', { detail }));
    forwardingEditor = false;
  }

  function onPluginReady(panel: RightPanelItem) {
    if (panel.externalPluginId !== 'wickslate') return;
    readyEditorKey = panelMountKey(panel);
    flushPendingEditor();
  }

  function onPluginUnready(panel: RightPanelItem) {
    if (panel.externalPluginId === 'wickslate' && readyEditorKey === panelMountKey(panel)) readyEditorKey = '';
  }

  function navigateTo(view: NavView) {
    closePanel();
    onnavigate?.(view);
  }

  function openProject() {
    closePanel();
    onproject?.();
  }

  function startNew() {
    closePanel();
    onnew?.();
  }

  function openPalette() {
    closePanel();
    onpalette?.();
  }

  function apiOptionsFor(pluginId: string): HostApiExtras {
    return {
      ...hostApiOptions,
      session: hostApiOptions.session ?? { id: sessionId, projectId },
      composer: {
        ...(hostApiOptions.composer ?? {}),
        addContext: (chip: ComposerContextInput) => onaddcontext?.(pluginId, chip),
        removeContext: (id: string) => onremovecontext?.(pluginId, id)
      },
      panel: {
        ...(hostApiOptions.panel ?? {}),
        close: () => closePanel()
      }
    };
  }

  const apiOptions = $derived(apiOptionsFor(activePluginId));
</script>

<svelte:window onkeydown={onWindowKey} onresize={onResize} />

{#snippet coreTabBody(id: string)}
  {#if id === HUB}
    <SessionHub
      {projectName}
      tabs={hubTabs}
      {activeId}
      {contextSize}
      {provider}
      {working}
      usageEnabled={pluginStore.isEnabled('plugin.usage')}
      statusEnabled={pluginStore.isEnabled('plugin.status')}
      onselect={(next) => {
        if (next === 'session') closePanel();
        else activeId = next;
      }}
      onnavigate={navigateTo}
      onproject={openProject}
      onnew={startNew}
      onpalette={openPalette}
    />
  {:else if id === 'core.context'}
    <div class="p-3">
      <ContextDetails {used} size={contextSize} {breakdown} sessionId={sessionId ?? ''} {oncache} />
    </div>
  {:else if id === 'core.files'}
    <SessionFilesPanel sessionId={sessionId ?? ''} {status} />
  {:else if id === 'core.spec'}
    <SpecView sessionId={sessionId ?? ''} />
  {:else if id === 'core.cache'}
    <CacheView sessionId={sessionId ?? ''} {status} />
  {/if}
{/snippet}

{#snippet panelBody(panel: RightPanelItem, panelGeneration: number, options: HostApiExtras)}
  {#if panel.externalPluginId && panel.entry}
    {#key projectId}
      <PluginMount
        pluginId={panel.externalPluginId}
        entry={panel.entry}
        css={panel.css ?? null}
        generation={panelGeneration}
        hostApiOptions={options}
        onReload={() => onreload?.(panelPluginId(panel))}
        onReady={() => onPluginReady(panel)}
        onUnready={() => onPluginUnready(panel)}
        fill={panel.frameless}
      />
    {/key}
  {:else if panel.component}
    {@const PanelComponent = panel.component}
    {#key `${projectId ?? ''}:${sessionId ?? ''}`}
      <PanelComponent sessionId={sessionId ?? ''} projectId={projectId ?? ''} registerback={(handler: (() => boolean) | null) => setPanelBack(panel.id, handler)} />
    {/key}
  {:else}
    <div class="grid h-full place-items-center p-4 text-[12px] text-fg-3">No panel content.</div>
  {/if}
{/snippet}

{#snippet mobilePanelContent(panel: RightPanelItem)}
  {#if !panel.frameless}
    <header class="flex h-12 shrink-0 items-center gap-1.5 border-b border-white/[0.07] bg-sidebar px-2.5">
      <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{panel.title}</span>
      {#if !panel.component}
        <button
          type="button"
          class="ui-press inline-flex size-11 shrink-0 items-center justify-center rounded-lg text-fg-soft transition-colors hover:bg-surface-hover hover:text-accent-local-fg"
          title="Reload panel"
          aria-label="Reload panel"
          onclick={() => onreload?.(panelPluginId(panel))}
        ><span class="text-[13px] leading-none">↻</span></button>
      {/if}
      <button
        type="button"
        class="ui-press inline-flex size-11 shrink-0 items-center justify-center rounded-lg text-fg-soft transition-colors hover:bg-surface-hover hover:text-fg-1"
        title="Close panel"
        aria-label="Close panel"
        onclick={closePanel}
      ><span class="text-[15px] leading-none">×</span></button>
    </header>
  {/if}
  {#if panel.frameless}
    <button
      type="button"
      title="Close panel"
      aria-label="Close panel"
      class="ui-press absolute top-2 right-2 z-10 inline-flex h-8 max-sm:h-11 items-center gap-1 rounded-[10px] border border-overlay-border bg-overlay-button px-2.5 text-[12px] font-medium text-fg-1 shadow-lg transition-colors hover:bg-overlay-button-hover"
      onclick={closePanel}
    ><span class="text-[15px] leading-none" aria-hidden="true">×</span> Close</button>
  {/if}
  <div class="min-h-0 flex-1 {panel.frameless ? 'overflow-hidden' : 'overflow-auto'}">
    {@render panelBody(panel, panelGeneration(panel), apiOptionsFor(panelPluginId(panel)))}
  </div>
{/snippet}

{#snippet panelContent()}
  {#if activeTab}
    {#if compact && activeTab.panel?.frameless}
      <button
        type="button"
        title="Close panel"
        aria-label="Close panel"
        class="ui-press absolute top-2 right-2 z-10 inline-flex h-8 max-sm:h-11 items-center gap-1 rounded-[10px] border border-overlay-border bg-overlay-button px-2.5 text-[12px] font-medium text-fg-1 shadow-lg transition-colors hover:bg-overlay-button-hover"
        onclick={closePanel}
      ><span class="text-[15px] leading-none" aria-hidden="true">×</span> Close</button>
    {/if}
    {#if activeTab.id === HUB && compact}
    <header class="flex h-12 shrink-0 items-center gap-1.5 border-b border-white/[0.07] bg-sidebar px-2.5">
      <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">Menu</span>
      <button type="button" title="Close panel" aria-label="Close panel" class="ui-press inline-flex size-11 shrink-0 items-center justify-center rounded-lg text-fg-soft transition-colors hover:bg-surface-hover hover:text-fg-1" onclick={closePanel}><span class="text-[15px] leading-none">×</span></button>
    </header>
    {/if}
    {#if activeTab.id !== HUB && !activeTab.panel?.frameless}
    <header class="flex h-12 shrink-0 items-center gap-2 border-b border-white/[0.07] bg-sidebar px-2.5">
      {#if coreMode}
        <button
          type="button"
          class="ui-press inline-flex size-9 max-sm:size-11 shrink-0 items-center justify-center rounded-xl bg-surface-raised text-fg-1 transition-colors hover:text-accent-local-fg"
          title="Back"
          aria-label="Back"
          onclick={back}
        ><span class="text-[15px] leading-none">←</span></button>
        <span class="min-w-0 flex-1 truncate font-display text-[13px] font-semibold text-fg-1">{activeTitle}</span>
      {:else}
        <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{activeTitle}</span>
        {#if panels.length > 1}
          <Select
            label="Select panel"
            value={active?.id ?? ''}
            class="h-8 max-w-[160px] rounded-lg border border-white/10 bg-surface-2 px-2 text-[12px]"
            options={panels.map((panel) => ({ value: panel.id, label: panel.title }))}
            onchange={choosePanel}
          />
        {/if}
        <button
          type="button"
          class="ui-press inline-flex size-7 max-sm:size-11 shrink-0 items-center justify-center rounded-lg text-fg-soft transition-colors hover:bg-surface-hover hover:text-accent-local-fg"
          title="Reload panel"
          aria-label="Reload panel"
          onclick={() => onreload?.(activePluginId)}
        ><span class="text-[13px] leading-none">↻</span></button>
        <button
          type="button"
          class="ui-press inline-flex size-7 max-sm:size-11 shrink-0 items-center justify-center rounded-lg text-fg-soft transition-colors hover:bg-surface-hover hover:text-fg-1"
          title="Close panel"
          aria-label="Close panel"
          onclick={closePanel}
        ><span class="text-[15px] leading-none">×</span></button>
      {/if}
    </header>
    {/if}
    <div class="ui-mobile-stage relative grid min-h-0 min-w-0 flex-1">
      {#key activeTab.id}
        <div
          class="col-start-1 row-start-1 min-h-0 min-w-0 flex-1 {activeTab.id === HUB || activeTab.panel?.frameless ? 'overflow-hidden' : 'overflow-auto'}"
          in:viewSwap|global={isReducedMotion() ? { skip: true } : { axis: 'x', direction: tabDirection, step: 'standard' }}
          out:fadeAt|global={isReducedMotion() ? { skip: true } : { step: 'exit' }}
          onoutrostart={blockOutgoingLayer}
          onintrostart={restoreIncomingLayer}
        >
          {#if coreMode && activeTab.id.startsWith('core.')}
            {@render coreTabBody(activeTab.id)}
          {:else if activeExternal}
            {@render panelBody(activeExternal, generation, apiOptions)}
          {:else}
            <div class="grid h-full place-items-center p-4 text-[12px] text-fg-3">No panel content.</div>
          {/if}
        </div>
      {/key}
    </div>
  {/if}
{/snippet}

<div bind:this={splitEl} data-testid="session-split" class="relative flex min-h-0 min-w-0 flex-1 {mobileTabMode ? 'flex-col' : ''}">
  {#if mobileTabMode}
    <div class="flex shrink-0 items-center border-b border-white/[0.07] bg-sidebar p-1.5">
      <Segmented
        label="Session and panels"
        items={[{ value: 'session', label: 'Session' }, ...mobilePanels.map((panel) => ({ value: panel.id, label: panel.title }))]}
        value={visibleMobilePanel ? visibleMobilePanel.id : 'session'}
        onValueChange={(next) => {
          if (next === 'session') {
            open = false;
          } else {
            activeId = next;
            open = true;
          }
        }}
        class="min-w-0 flex-1 gap-1 rounded-xl border-0 bg-surface-input p-1 shadow-none"
        itemClass="min-h-11 min-w-0 flex-1 shrink justify-center truncate rounded-lg px-3 py-2 font-display text-[12px] font-semibold"
      />
    </div>
    <div
      bind:this={mobileStageEl}
      class="ui-mobile-stage relative grid min-h-0 min-w-0 flex-1 grid-cols-1 grid-rows-1 overflow-hidden"
    >
      <div
        data-testid="mobile-session-side"
        data-mobile-pane="session"
        class="col-start-1 row-start-1 flex min-h-0 min-w-0 flex-col"
        style="visibility: hidden"
        inert={Boolean(visibleMobilePanel)}
        aria-hidden={visibleMobilePanel ? 'true' : undefined}
      >
        {@render children()}
      </div>
      {#each mobilePanels as panel (panel.id)}
        {#if visibleMobilePanel?.id === panel.id || mobileMounted[panel.id]}
          <div
            data-testid="right-panel"
            data-mobile-panel={panel.id}
            data-mobile-pane={panel.id}
            class="relative col-start-1 row-start-1 flex min-h-0 min-w-0 flex-col border-l border-white/[0.08] bg-sidebar"
            style="visibility: hidden"
            inert={visibleMobilePanel?.id !== panel.id}
            aria-hidden={visibleMobilePanel?.id !== panel.id ? 'true' : undefined}
          >
            {@render mobilePanelContent(panel)}
          </div>
        {/if}
      {/each}
    </div>
  {:else}
    <Resizable
      bind:layout={layout}
      step={2}
      largeStep={10}
      onLayoutCommit={persistLayout}
      class="flex min-h-0 min-w-0 flex-1"
    >
      <ResizablePanel id="main" class="flex min-h-0 min-w-0 flex-1 flex-col">
        <div bind:this={mainContentEl} data-testid="session-main-content" class="flex min-h-0 min-w-0 flex-1 flex-col">
          {@render children()}
        </div>
      </ResizablePanel>
      {#if desktopMounted}
        <ResizableHandle
          aria-label="Resize right panel"
          onpointerdown={settleActivePush}
          onkeydown={(event) => {
            if (event.key.startsWith('Arrow') || event.key === 'Home' || event.key === 'End' || event.key === 'Enter') {
              settleActivePush();
            }
          }}
          class="group relative w-px shrink-0 cursor-col-resize bg-white/8 transition-colors hover:bg-white/14 data-[dragging]:bg-brand/70"
        >
          <span
            class="pointer-events-none absolute top-1/2 left-1/2 h-8 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white/14 transition-all group-hover:bg-fg-3/70 group-data-[dragging]:h-12 group-data-[dragging]:bg-brand group-data-[dragging]:shadow-[0_0_12px_rgba(235,83,36,0.55)]"
          ></span>
        </ResizableHandle>
        <ResizablePanel
          id="right-panel"
          defaultSize={`${width}px`}
          minSize={panelPhase === 'open' ? `${MIN_WIDTH}px` : '0px'}
          maxSize="60%"
          data-testid="right-panel"
          aria-label={activeTitle}
          class="relative flex min-h-0 shrink-0 flex-col {panelPhase === 'open' ? '' : 'overflow-visible'}"
        >
          <div
            bind:this={panelSlideEl}
            data-testid="right-panel-slide"
            class="flex min-h-0 flex-1 flex-col border-l border-white/[0.08] bg-sidebar {panelPhase === 'open' ? 'relative w-full' : 'absolute inset-y-0 right-0 z-20 h-full'} {panelPhase === 'exiting' ? 'pointer-events-none' : ''}"
            style:width={panelPhase === 'open' ? undefined : `${desktopPanelWidth}px`}
            aria-hidden={panelPhase === 'exiting' ? 'true' : undefined}
            inert={panelPhase === 'exiting'}
          >
            {#if activeTab?.panel?.frameless}
              <button
                type="button"
                title="Close panel"
                aria-label="Close panel"
                class="ui-press absolute top-2 right-2 z-10 inline-flex h-8 items-center gap-1 rounded-[10px] border border-overlay-border bg-overlay-button px-2.5 text-[12px] font-medium text-fg-1 shadow-lg transition-colors hover:bg-overlay-button-hover"
                onclick={closePanel}
              ><span class="text-[15px] leading-none" aria-hidden="true">×</span> Close</button>
            {/if}
            {@render panelContent()}
          </div>
        </ResizablePanel>
      {/if}
    </Resizable>
  {/if}
  <Drawer
    side="right"
    open={compactSheetOpen}
    onOpenChange={(next) => {
      if (!next) closePanel();
    }}
  >
    <DrawerBackdrop class="ui-backdrop fixed inset-0 z-30 bg-black/50" />
    <DrawerContent
      data-testid="right-panel"
      aria-label={activeTitle}
      class="ui-drawer-right relative after:hidden flex h-full max-h-none w-full max-w-none flex-col gap-0 border-0 border-l border-white/[0.08] bg-sidebar p-0 shadow-2xl backdrop-blur-xl safe-pb safe-pr"
      style="width:{viewportWidth <= 640 ? '100%' : Math.min(width, viewportWidth) + 'px'}"
    >
      {@render panelContent()}
    </DrawerContent>
  </Drawer>
</div>

