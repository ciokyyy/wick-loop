<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ComposerContextInput, HostApiExtras } from '$lib/plugins/hostApi';
  import type { RightPanelItem } from '$lib/plugins/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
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
  let containerEl = $state<HTMLElement | null>(null);
  const stored = readStoredWidth();
  let width = $state(stored ?? 420);
  let userSized = stored !== null;
  let viewportWidth = $state(typeof window === 'undefined' ? 1200 : window.innerWidth);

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

  $effect(() => {
    const panel = active;
    if (panel && !userSized && typeof panel.defaultWidth === 'number') width = panel.defaultWidth;
  });

  function clampWidth(value: number): number {
    const containerWidth = containerEl?.getBoundingClientRect().width ?? 0;
    const upper = Math.max(MIN_WIDTH, 0.6 * containerWidth);
    return Math.min(Math.max(value, MIN_WIDTH), upper);
  }

  function setWidth(next: number) {
    width = clampWidth(next);
    userSized = true;
    try {
      if (typeof localStorage !== 'undefined') localStorage.setItem(WIDTH_KEY, String(width));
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

  function resizeKey(event: KeyboardEvent) {
    if (compact) return;
    if (event.key === 'ArrowLeft') {
      event.preventDefault();
      setWidth(width + 20);
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      setWidth(width - 20);
    }
  }

  function startDrag(event: PointerEvent) {
    if (compact) return;
    event.preventDefault();
    const startX = event.clientX;
    const startWidth = width;
    const move = (next: PointerEvent) => setWidth(startWidth + (startX - next.clientX));
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  }
  function separatorResize(node: HTMLElement) {
    node.tabIndex = 0;
    const down = (event: PointerEvent) => startDrag(event);
    const key = (event: KeyboardEvent) => resizeKey(event);
    node.addEventListener('pointerdown', down);
    node.addEventListener('keydown', key);
    return {
      destroy() {
        node.removeEventListener('pointerdown', down);
        node.removeEventListener('keydown', key);
      }
    };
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
    <header class="flex h-12 shrink-0 items-center gap-2 border-b border-border px-3">
      <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-fg-1">{active.title}</span>
      {#if panels.length > 1}
        <Select
          label="Select panel"
          value={active.id}
          class="h-8 max-w-[160px] px-2 text-[12px]"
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

<div bind:this={containerEl} data-testid="session-split" class="flex min-h-0 min-w-0 flex-1">
  <div class="flex min-h-0 min-w-0 flex-1 flex-col">
    {@render children()}
  </div>
  {#if open && active}
    {#if compact}
      <button
        type="button"
        aria-label="Close panel backdrop"
        class="fixed inset-0 z-30 bg-black/40"
        onclick={closePanel}
      ></button>
      <aside
        data-testid="right-panel"
        class="fixed inset-y-0 right-0 z-40 flex w-full flex-col border-l border-border bg-surface-1 shadow-xl"
        in:sheetSlide|global={{ side: 'right' }}
        style="width:{Math.min(width, viewportWidth)}px"
        aria-label={active.title}
      >
        {@render panelContent()}
      </aside>
    {:else}
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize right panel"
        class="w-1 shrink-0 cursor-col-resize bg-border/60 hover:bg-border"
        use:separatorResize
      ></div>
      <aside
        data-testid="right-panel"
        class="flex min-h-0 shrink-0 flex-col border-l border-border bg-surface-1"
        style="width:{width}px"
        aria-label={active.title}
      >
        {@render panelContent()}
      </aside>
    {/if}
  {/if}
</div>
