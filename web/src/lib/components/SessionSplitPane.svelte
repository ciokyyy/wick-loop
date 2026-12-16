<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ComposerContextInput, HostApiExtras } from '$lib/plugins/hostApi';
  import type { RightPanelItem } from '$lib/plugins/types';
  import type { ContextBreakdown, SessionStatus } from '$lib/api/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { Resizable, ResizableHandle, ResizablePanel } from '@ui-sdk/svelte/resizable';
  import PluginMount from './PluginMount.svelte';
  import Select from './Select.svelte';
  import ContextDetails from './ContextDetails.svelte';
  import SessionFilesPanel from './SessionFilesPanel.svelte';
  import SpecView from './SpecView.svelte';
  import CacheView from './CacheView.svelte';
  import { sheetSlide, viewSwap } from '$lib/motion';

  let {
    open = $bindable(false),
    panels = [],
    activeId = $bindable<string | null>(null),
    sessionId = null,
    projectId = null,
    status = 'idle',
    working = false,
    used = null,
    contextSize = 0,
    breakdown = null,
    oncache,
    hostApiOptions = {},
    onclose,
    onreload,
    onaddcontext,
    onremovecontext,
    children
  }: {
    open?: boolean;
    panels?: RightPanelItem[];
    activeId?: string | null;
    sessionId?: string | null;
    projectId?: string | null;
    status?: SessionStatus;
    working?: boolean;
    used?: number | null;
    contextSize?: number;
    breakdown?: ContextBreakdown | null;
    oncache?: () => void;
    hostApiOptions?: HostApiExtras;
    onclose?: (pluginId: string) => void;
    onreload?: (pluginId: string) => void;
    onaddcontext?: (pluginId: string, chip: ComposerContextInput) => void;
    onremovecontext?: (pluginId: string, id: string) => void;
    children: Snippet;
  } = $props();

  const WIDTH_KEY = 'wick:right-panel-width';
  const MIN_WIDTH = 320;
  const CORE_TABS = [
    { id: 'core.context', title: 'Context' },
    { id: 'core.files', title: 'Files' },
    { id: 'core.spec', title: 'Spec' },
    { id: 'core.cache', title: 'Cache' }
  ];
  let splitEl = $state<HTMLElement | null>(null);
  const stored = readStoredWidth();
  let width = $state(stored ?? 420);
  let userSized = stored !== null;
  let viewportWidth = $state(typeof window === 'undefined' ? 1200 : window.innerWidth);
  let layout = $state<number[]>([100]);
  let syncedKey = '';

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
  const active = $derived(panels.find((panel) => panel.id === activeId) ?? panels[0] ?? null);
  const activeTab = $derived(
    coreMode
      ? tabs.find((tab) => tab.id === activeId) ??
          (activeId && !activeId.startsWith('core.') ? null : tabs[0] ?? null)
      : active
        ? { id: active.id, title: active.title, panel: active }
        : null
  );
  const activeExternal = $derived(activeTab?.panel ?? (coreMode ? undefined : active ?? undefined));
  const activeTitle = $derived(activeTab?.title ?? '');
  const activePluginId = $derived(
    coreMode ? (activeTab?.panel ? panelPluginId(activeTab.panel) : 'core') : active ? panelPluginId(active) : ''
  );
  const generation = $derived(
    activeExternal?.externalPluginId
      ? pluginStore.plugins.find((plugin) => plugin.id === activeExternal.externalPluginId)?.generation ?? 0
      : 0
  );
  const compact = $derived(viewportWidth <= 900);

  function clampPercent(pct: number, total: number) {
    const minPct = (MIN_WIDTH / total) * 100;
    const maxPct = Math.max(minPct, 60);
    return Math.min(Math.max(pct, minPct), maxPct);
  }

  $effect(() => {
    const panel = active;
    if (panel && !userSized && typeof panel.defaultWidth === 'number') width = panel.defaultWidth;
  });

  $effect(() => {
    const showPanel = open && activeTab && !compact;
    const count = showPanel ? 2 : 1;
    const total = splitEl?.getBoundingClientRect().width || viewportWidth || 1200;
    const key = `${count}:${activeTab?.id ?? ''}:${active?.defaultWidth ?? ''}:${total}`;
    if (key === syncedKey) return;
    syncedKey = key;
    if (!showPanel) {
      layout = [100];
      return;
    }
    const pct = clampPercent((width / total) * 100, total);
    layout = [100 - pct, pct];
  });

  function persistLayout(next: number[]) {
    if (next.length < 2 || !splitEl) return;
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
    if (event.key === 'Escape' && open) {
      event.preventDefault();
      closePanel();
    }
  }

  function choosePanel(next: string) {
    activeId = next;
  }

  const apiOptions = $derived.by<HostApiExtras>(() => {
    const pluginId = activePluginId;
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
  });
</script>

<svelte:window onkeydown={onWindowKey} onresize={onResize} />

{#snippet coreTabBody(id: string)}
  {#if id === 'core.context'}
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

{#snippet panelContent()}
  {#if activeTab}
    <header class="flex h-12 shrink-0 items-center gap-1.5 border-b border-white/[0.07] bg-[#0B0D14] px-2.5">
      {#if !coreMode && panels.length > 1}
        <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{activeTitle}</span>
        <Select
          label="Select panel"
          value={active?.id ?? ''}
          class="h-8 max-w-[160px] rounded-lg border border-white/10 bg-[#161A27] px-2 text-[12px]"
          options={panels.map((panel) => ({ value: panel.id, label: panel.title }))}
          onchange={choosePanel}
        />
      {:else if coreMode}
        <div role="tablist" aria-label="Right inspector" class="flex min-w-0 flex-1 items-center gap-1 rounded-xl bg-[#131620] p-1">
          {#each tabs as tab (tab.id)}
            <button
              type="button"
              role="tab"
              aria-selected={activeTitle === tab.title}
              class="ui-press min-w-0 flex-1 truncate rounded-lg px-2 py-1.5 max-sm:min-h-11 font-display text-[11px] font-semibold transition-colors {activeTitle === tab.title ? 'bg-[#1B2030] text-[#FFB37A] shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]' : 'text-[#7A819A] hover:text-fg-2'}"
              onclick={() => (activeId = tab.id)}
            >{tab.title}</button>
          {/each}
        </div>
      {:else}
        <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{activeTitle}</span>
      {/if}
      <button
        type="button"
        class="ui-press inline-flex size-7 max-sm:size-11 shrink-0 items-center justify-center rounded-lg text-[#7A819A] transition-colors hover:bg-[#181D2B] hover:text-[#FFB37A]"
        title="Reload panel"
        aria-label="Reload panel"
        onclick={() => onreload?.(activePluginId)}
      ><span class="text-[13px] leading-none">↻</span></button>
      <button
        type="button"
        class="ui-press inline-flex size-7 max-sm:size-11 shrink-0 items-center justify-center rounded-lg text-[#7A819A] transition-colors hover:bg-[#181D2B] hover:text-fg-1"
        title="Close panel"
        aria-label="Close panel"
        onclick={closePanel}
      ><span class="text-[15px] leading-none">×</span></button>
    </header>
    {#key activeTab.id}
      <div class="min-h-0 flex-1 overflow-auto" in:viewSwap|global>
        {#if coreMode && activeTab.id.startsWith('core.')}
          {@render coreTabBody(activeTab.id)}
        {:else if activeExternal?.externalPluginId && activeExternal.entry}
          <PluginMount
            pluginId={activeExternal.externalPluginId}
            entry={activeExternal.entry}
            css={activeExternal.css ?? null}
            {generation}
            hostApiOptions={apiOptions}
            onReload={() => onreload?.(activePluginId)}
          />
        {:else if activeExternal?.component}
          {@const PanelComponent = activeExternal.component}
          <PanelComponent />
        {:else}
          <div class="grid h-full place-items-center p-4 text-[12px] text-fg-3">No panel content.</div>
        {/if}
      </div>
    {/key}
  {/if}
{/snippet}

<div bind:this={splitEl} data-testid="session-split" class="flex min-h-0 min-w-0 flex-1">
  <Resizable
    bind:layout={layout}
    step={2}
    largeStep={10}
    onLayoutCommit={persistLayout}
    class="flex min-h-0 min-w-0 flex-1"
  >
    <ResizablePanel id="main" class="flex min-h-0 min-w-0 flex-1 flex-col">
      {@render children()}
    </ResizablePanel>
    {#if open && activeTab && !compact}
      <ResizableHandle
        aria-label="Resize right panel"
        class="group relative w-px shrink-0 cursor-col-resize bg-white/8 transition-colors hover:bg-white/14 data-[dragging]:bg-brand/70"
      >
        <span
          class="pointer-events-none absolute top-1/2 left-1/2 h-8 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white/14 transition-all group-hover:bg-fg-3/70 group-data-[dragging]:h-12 group-data-[dragging]:bg-brand group-data-[dragging]:shadow-[0_0_12px_rgba(255,122,61,0.55)]"
        ></span>
      </ResizableHandle>
      <ResizablePanel
        id="right-panel"
        defaultSize={`${width}px`}
        minSize="320px"
        maxSize="60%"
        data-testid="right-panel"
        aria-label={activeTitle}
        class="flex min-h-0 shrink-0 flex-col border-l border-white/[0.08] bg-[#0B0D14]"
      >
        {@render panelContent()}
      </ResizablePanel>
    {/if}
  </Resizable>
  {#if open && activeTab && compact}
    <button
      type="button"
      aria-label="Close panel backdrop"
      class="fixed inset-0 z-30 bg-black/50"
      onclick={closePanel}
    ></button>
    <aside
      data-testid="right-panel"
      class="fixed inset-y-0 right-0 z-40 flex w-full flex-col border-l border-white/[0.08] bg-[#0B0D14] shadow-2xl backdrop-blur-xl safe-pt safe-pb safe-pr"
      in:sheetSlide|global={{ side: 'right' }}
      style="width:{Math.min(width, viewportWidth)}px"
      aria-label={activeTitle}
    >
      {@render panelContent()}
    </aside>
  {/if}
</div>

