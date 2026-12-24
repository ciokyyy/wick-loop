<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PluginStatusDto, Project, Session, SessionStatus } from '$lib/api/types';
  import { resolveIcon } from '$lib/plugins/icons';
  import { appPath, appSettingsPath } from '$lib/apps/paths';
  import Menu from '@lucide/svelte/icons/menu';
  import { pushOverlay } from '$lib/overlayStack.svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import PanelRight from '@lucide/svelte/icons/panel-right';
  import Tooltip from './ui/tooltip.svelte';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import EmptyState from './EmptyState.svelte';

  let {
    project,
    plugin = null,
    view,
    session = null,
    sessions = [],
    statuses = {},
    onselect,
    onnew,
    onpanel,
    children
  }: {
    project: Project;
    plugin?: PluginStatusDto | null;
    view: 'app' | 'appSession' | 'appSettings';
    session?: Session | null;
    sessions?: Session[];
    statuses?: Record<string, SessionStatus>;
    onselect: (id: string) => void;
    onnew: () => void;
    onpanel?: () => void;
    children?: Snippet;
  } = $props();

  let mobileOpen = $state(false);
  $effect(() => {
    if (!mobileOpen) return;
    return pushOverlay(() => {
      mobileOpen = false;
    });
  });
  const pluginId = $derived(plugin?.id ?? project.appPluginId ?? '');
  const appManifest = $derived(plugin?.manifest?.app ?? null);
  const title = $derived(appManifest?.title ?? project.name);
  const icon = $derived(appManifest?.icon ?? 'plug');
  const stateLabel = $derived(plugin?.throttled ? 'server throttled' : 'server ' + (plugin?.state ?? 'idle'));
  const AppIcon = $derived(resolveIcon(icon));
  const dotClass = (id: string) => {
    const state = statuses[id] ?? 'idle';
    if (state === 'working') return 'bg-brand';
    if (state === 'failed') return 'bg-status-failed';
    return 'bg-fg-4';
  };
  function selectSession(id: string) {
    mobileOpen = false;
    onselect(id);
  }
  function newSession() {
    mobileOpen = false;
    onnew();
  }
</script>

{#snippet appSidebar()}
  <div class="flex h-[54px] shrink-0 items-center gap-2 border-b border-white/[0.07] px-3">
    <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-surface-2 text-fg-2"><AppIcon class="size-4" /></span>
    <div class="min-w-0 flex-1">
      <div class="truncate font-display text-[13.5px] font-semibold tracking-[-0.01em] text-fg-1">{title}</div>
      <div class="font-mono text-[9.5px] uppercase tracking-[0.14em] text-fg-4">App</div>
    </div>
    <Tooltip label="New App Session" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg bg-brand text-brand-fg transition-transform hover:scale-105" onclick={newSession}>
      <Plus class="size-4" />
    </Tooltip>
  </div>
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
    <div class="px-3 pt-3 pb-1 font-mono text-[10px] uppercase tracking-[0.14em] text-fg-4">App Sessions</div>
    <div class="flex flex-1 flex-col gap-0.5 overflow-y-auto px-2 py-1">
      {#if sessions.length === 0}
<EmptyState icon={MessageSquare} title="No App Sessions yet." description="Start one with the + button." />
      {/if}
      {#each sessions as item (item.id)}
        <button
          type="button"
          class="flex min-h-9 min-w-0 items-center gap-2 rounded-lg px-2 text-left text-[12.5px] transition-colors {item.id === session?.id ? 'bg-[var(--accent-local-soft)] text-fg-1' : 'text-fg-2 hover:bg-surface-2 hover:text-fg-1'}"
          aria-current={item.id === session?.id ? 'page' : undefined}
          onclick={() => selectSession(item.id)}
        >
          <span class="size-1.5 shrink-0 rounded-full {dotClass(item.id)}" aria-hidden="true"></span>
          <span class="truncate">{item.title}</span>
        </button>
      {/each}
    </div>
  </div>
  <div class="flex h-11 shrink-0 items-center justify-between gap-2 border-t border-white/[0.07] px-3 text-[11.5px]">
    <a class="rounded-md px-1 py-0.5 text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" href="/" onclick={() => (mobileOpen = false)}>Wick</a>
    <a class="rounded-md px-1 py-0.5 text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" href={appSettingsPath(pluginId, 'general')} onclick={() => (mobileOpen = false)}>App settings</a>
  </div>
{/snippet}

<div class="flex h-[100dvh] min-h-[100dvh] w-full overflow-hidden bg-surface-0" data-testid="app-shell" data-layout="default">
  <aside class="hidden w-[260px] shrink-0 flex-col overflow-hidden border-r border-white/[0.07] bg-sidebar lg:flex" aria-label="App sidebar">
    {@render appSidebar()}
  </aside>
  {#if mobileOpen}
    <div class="fixed inset-0 z-40 flex lg:hidden">
      <button type="button" class="absolute inset-0 bg-black/60" aria-label="Close App navigation" onclick={() => (mobileOpen = false)}></button>
      <aside class="relative flex h-full w-[260px] max-w-[85vw] flex-col overflow-hidden border-r border-white/[0.07] bg-sidebar shadow-2xl" aria-label="App navigation">
        {@render appSidebar()}
      </aside>
    </div>
  {/if}
  <main class="flex min-w-0 flex-1 flex-col overflow-hidden safe-pl safe-pr">
    <header class="flex min-h-[54px] shrink-0 items-center gap-2.5 border-b border-white/[0.07] bg-surface-0/90 px-3.5 backdrop-blur-xl">
      <button type="button" class="ui-press grid size-9 shrink-0 place-items-center rounded-lg text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1 lg:hidden" aria-label="Open App navigation" aria-expanded={mobileOpen} onclick={() => (mobileOpen = true)}>
        <Menu class="size-4" />
      </button>
      {#if view === 'appSession' && session}
        <span class="size-1.5 shrink-0 rounded-full {dotClass(session.id)}" aria-hidden="true"></span>
        <h1 class="min-w-0 flex-1 truncate font-display text-[14px] font-semibold tracking-[-0.01em] text-fg-1">{session.title}</h1>
        <span class="hidden shrink-0 rounded-full border border-white/[0.08] bg-surface-2 px-2 py-0.5 text-[10.5px] text-fg-3 sm:inline">{title}</span>
        <a class="ui-press inline-flex min-h-8 shrink-0 items-center rounded-lg border border-white/[0.08] bg-surface-input px-2.5 text-[12px] text-fg-2 transition-colors hover:bg-surface-raised hover:text-fg-1" href={appPath(pluginId)}>App home</a>
        <button type="button" class="ui-press inline-flex min-h-8 shrink-0 items-center gap-1 rounded-lg border border-white/[0.08] bg-surface-input px-2.5 text-[12px] text-fg-2 transition-colors hover:bg-surface-raised hover:text-fg-1" onclick={onpanel}>
          <PanelRight class="size-3.5" /><span class="max-sm:hidden">Panel</span>
        </button>
      {:else}
        <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-surface-2 text-fg-2"><AppIcon class="size-4" /></span>
        <h1 class="min-w-0 truncate font-display text-[14px] font-semibold tracking-[-0.01em] text-fg-1">{title}</h1>
        <span class="hidden shrink-0 rounded-full border border-white/[0.08] bg-surface-2 px-2 py-0.5 font-mono text-[10px] uppercase tracking-[0.1em] text-fg-3 sm:inline">App</span>
        <span class="hidden shrink-0 rounded-full border border-white/[0.08] bg-surface-2 px-2 py-0.5 font-mono text-[10px] text-fg-3 sm:inline">{stateLabel}</span>
        <a class="ui-press ml-auto inline-flex min-h-8 shrink-0 items-center rounded-lg border border-white/[0.08] bg-surface-input px-2.5 text-[12px] text-fg-2 transition-colors hover:bg-surface-raised hover:text-fg-1" href={appSettingsPath(pluginId, 'general')}>App settings</a>
      {/if}
    </header>
    <div class="flex min-h-0 flex-1 flex-col overflow-hidden">
      {@render children?.()}
    </div>
  </main>
</div>
