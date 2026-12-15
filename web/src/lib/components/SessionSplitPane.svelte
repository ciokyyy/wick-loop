<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ComposerContextInput, HostApiExtras } from '$lib/plugins/hostApi';
  import type { RightPanelItem } from '$lib/plugins/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { Resizable, ResizableHandle, ResizablePanel } from '@ui-sdk/svelte/resizable';
  import PluginMount from './PluginMount.svelte';
  import Select from './Select.svelte';
  import { sheetSlide } from '$lib/motion';

  let {
    open = $bindable(false),
    panels = [],
    activeId = $bindable<string | null>(null),
    sessionId = null,
    projectId = null,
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
    hostApiOptions?: HostApiExtras;
    onclose?: (pluginId: string) => void;
    onreload?: (pluginId: string) => void;
    onaddcontext?: (pluginId: string, chip: ComposerContextInput) => void;
    onremovecontext?: (pluginId: string, id: string) => void;
    children: Snippet;
  } = $props();

  const WIDTH_KEY = 'wick:right-panel-width';
  const MIN_WIDTH = 320;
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

  const active = $derived(panels.find((panel) => panel.id === activeId) ?? panels[0] ?? null);
  const activePluginId = $derived(active ? panelPluginId(active) : '');
  const generation = $derived(
    active?.externalPluginId
      ? pluginStore.plugins.find((plugin) => plugin.id === active.externalPluginId)?.generation ?? 0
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
    const showPanel = open && active && !compact;
    const count = showPanel ? 2 : 1;
    const total = splitEl?.getBoundingClientRect().width || viewportWidth || 1200;
    const key = `${count}:${active?.id ?? ''}:${active?.defaultWidth ?? ''}:${total}`;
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

{#snippet panelContent()}
  {#if active}
    <header class="flex h-12 shrink-0 items-center gap-2 border-b border-border bg-surface-1/85 px-3 backdrop-blur-md">
      <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{active.title}</span>
      {#if panels.length > 1}
        <Select
          label="Select panel"
          value={active.id}
          class="h-8 max-w-[160px] rounded-lg border border-border bg-surface-2/70 px-2 text-[12px]"
          options={panels.map((panel) => ({ value: panel.id, label: panel.title }))}
          onchange={choosePanel}
        />
      {/if}
      <button
        type="button"
        class="rounded-lg px-2 py-1 text-[12px] text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
        title="Reload panel"
        onclick={() => onreload?.(activePluginId)}
      >Reload</button>
      <button
        type="button"
        class="rounded-lg px-2 py-1 text-[12px] text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
        title="Close panel"
        onclick={closePanel}
      >Close</button>
    </header>
    <div class="min-h-0 flex-1 overflow-auto">
      {#if active.externalPluginId && active.entry}
        <PluginMount
          pluginId={active.externalPluginId}
          entry={active.entry}
          css={active.css ?? null}
          {generation}
          hostApiOptions={apiOptions}
          onReload={() => onreload?.(activePluginId)}
        />
      {:else if active.component}
        {@const PanelComponent = active.component}
        <PanelComponent />
      {:else}
        <div class="grid h-full place-items-center p-4 text-[12px] text-fg-3">No panel content.</div>
      {/if}
    </div>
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
    {#if open && active && !compact}
      <ResizableHandle
        aria-label="Resize right panel"
        class="group relative w-px shrink-0 cursor-col-resize bg-border transition-colors hover:bg-border-strong data-[dragging]:bg-accent"
      >
        <span
          class="pointer-events-none absolute top-1/2 left-1/2 h-8 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full bg-border-strong/70 transition-all group-hover:bg-fg-3/70 group-data-[dragging]:bg-accent"
        ></span>
      </ResizableHandle>
      <ResizablePanel
        id="right-panel"
        defaultSize={`${width}px`}
        minSize="320px"
        maxSize="60%"
        data-testid="right-panel"
        aria-label={active.title}
        class="flex min-h-0 shrink-0 flex-col border-l border-border bg-surface-1/85 backdrop-blur-md"
      >
        {@render panelContent()}
      </ResizablePanel>
    {/if}
  </Resizable>
  {#if open && active && compact}
    <button
      type="button"
      aria-label="Close panel backdrop"
      class="fixed inset-0 z-30 bg-black/40"
      onclick={closePanel}
    ></button>
    <aside
      data-testid="right-panel"
      class="fixed inset-y-0 right-0 z-40 flex w-full flex-col border-l border-border bg-surface-1/95 shadow-xl backdrop-blur-xl"
      in:sheetSlide|global={{ side: 'right' }}
      style="width:{Math.min(width, viewportWidth)}px"
      aria-label={active.title}
    >
      {@render panelContent()}
    </aside>
  {/if}
</div>
