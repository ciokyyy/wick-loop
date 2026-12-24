<script lang="ts">
  import type { Component } from 'svelte';
  import { fadeAt, sheetSlide } from '$lib/motion';
  import { cn } from '$lib/utils';
  import Activity from '@lucide/svelte/icons/activity';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Code from '@lucide/svelte/icons/code';
  import FileText from '@lucide/svelte/icons/file-text';
  import Layout from '@lucide/svelte/icons/layout';
  import Plug from '@lucide/svelte/icons/plug';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Search from '@lucide/svelte/icons/search';
  import SettingsIcon from '@lucide/svelte/icons/settings';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Wrench from '@lucide/svelte/icons/wrench';
  import X from '@lucide/svelte/icons/x';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { pushOverlay } from '$lib/overlayStack.svelte';
  import SidebarApps from './SidebarApps.svelte';

  type NavRow = {
    id: string;
    title: string;
    icon: Component;
    active?: boolean;
    dot?: 'green';
    disabled?: boolean;
    desc?: string;
    onselect: () => void;
  };

  let {
    onsettings,
    onproject,
    oneditor = () => {},
    ondocs = () => {},
    onprompts = () => {},
    onskills = () => {},
    onplugins = () => {},
    projectName = '',
    onstatus = () => {},
    onproviders,
    onusage,
    onpalette,
    active = '',
    open = $bindable(false),
    editorDisabledReason = '',
    docsDisabledReason = ''
  }: {
    onsettings: () => void;
    onproject?: () => void;
    oneditor?: () => void;
    ondocs?: () => void;
    onprompts?: () => void;
    onskills?: () => void;
    onplugins?: () => void;
    projectName?: string;
    onstatus?: () => void;
    onproviders: () => void;
    onusage: () => void;
    onpalette?: () => void;
    active?: string;
    open?: boolean;
    editorDisabledReason?: string;
    docsDisabledReason?: string;
  } = $props();

  function go(run: () => void) {
    open = false;
    run();
  }

  function toBody(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }

  const projectRows = $derived<NavRow[]>([
    { id: 'project', title: 'Project settings', icon: Wrench, active: active === 'project', onselect: () => onproject?.() },
    { id: 'editor', title: 'Editor', icon: Layout, active: active === 'editor', disabled: Boolean(editorDisabledReason), desc: editorDisabledReason || undefined, onselect: oneditor },
    { id: 'docs', title: 'Docs', icon: FileText, active: active === 'docs', disabled: Boolean(docsDisabledReason), desc: docsDisabledReason || undefined, onselect: ondocs }
  ]);

  const pageRows = $derived<NavRow[]>([
    { id: 'prompts', title: 'Prompts', icon: Sparkles, active: active === 'prompts', onselect: () => onprompts() },
    { id: 'skills', title: 'Skills', icon: Code, active: active === 'skills', onselect: () => onskills() },
    { id: 'plugins', title: 'Plugins', icon: Puzzle, active: active === 'plugins', onselect: () => onplugins() }
  ]);

  const settingsRows = $derived.by(() => {
    const rows: NavRow[] = [
      { id: 'settings', title: 'Settings', icon: SettingsIcon, active: active === 'settings', onselect: () => onsettings() },
      { id: 'providers', title: 'Providers', icon: Plug, active: active === 'providers', onselect: () => onproviders() }
    ];
    if (pluginStore.isEnabled('plugin.usage')) {
      rows.push({ id: 'usage', title: 'Usage', icon: ChartColumn, active: active === 'usage', onselect: () => onusage() });
    }
    if (pluginStore.isEnabled('plugin.status')) {
      rows.push({ id: 'status', title: 'Status', icon: Activity, active: active === 'status', dot: 'green', onselect: () => onstatus() });
    }
    return rows;
  });

  const commandRows = $derived<NavRow[]>([
    { id: 'commands', title: 'Commands', icon: Search, active: active === 'commands', onselect: () => onpalette?.() }
  ]);
  let asideEl = $state<HTMLElement | null>(null);
  let triggerEl = $state<HTMLElement | null>(null);
  const workspaceInitial = $derived((projectName || 'W').charAt(0).toUpperCase());

  $effect(() => {
    if (!open) return;
    return pushOverlay(() => {
      open = false;
    }, { root: () => asideEl, trigger: () => triggerEl });
  });
</script>
<button bind:this={triggerEl}
  type="button"
  aria-label="Settings"
  aria-expanded={open}
  class={cn(
    'inline-grid size-11 sm:size-9 shrink-0 place-items-center rounded-xl border border-border/80 bg-surface-1/80 p-0 text-fg-2 shadow-none transition-colors hover:border-border-strong hover:bg-surface-2 hover:text-fg-1 ui-focus-ring ui-press',
    open && 'border-border-strong bg-surface-2 text-fg-1'
  )}
  onclick={() => (open = !open)}
>
  <SlidersHorizontal class="size-4" />
</button>
{#if open}
  <button
    type="button"
    aria-label="Close settings menu"
    class="fixed inset-0 z-[39] border-0 bg-black/55 p-0 backdrop-blur-[2px]"
    use:toBody
    transition:fadeAt|global={{ step: 'instant' }}
    onclick={() => (open = false)}
  ></button>
  <aside
    class="fixed right-0 bottom-0 z-40 flex w-full flex-col border-l border-white/[0.08] bg-sidebar shadow-2xl backdrop-blur-xl sm:w-[420px] safe-pb safe-pr"
    style="top: var(--app-header-height, 54px)"
    aria-label="Settings menu"
    bind:this={asideEl}
    use:toBody
    in:sheetSlide|global={{ side: 'right', step: 'enter' }}
    out:sheetSlide|global={{ side: 'right', step: 'exit' }}
  >
    <nav aria-label="Menu" class="flex h-full min-h-0 flex-1 flex-col bg-sidebar">
      <div class="flex shrink-0 items-center justify-end px-3 pt-2 sm:hidden">
        <button type="button" aria-label="Close settings menu" class="ui-press inline-grid size-11 place-items-center rounded-lg text-fg-2 transition-colors hover:bg-surface-hover hover:text-fg-1" onclick={() => (open = false)}><X class="size-4" /></button>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-3 pt-2.5 pb-2">
        <button
          type="button"
          class="ui-press flex min-h-11 w-full items-center gap-2.5 rounded-2xl border border-brand/25 bg-surface-selected px-2.5 text-left transition-colors hover:border-brand/40"
          onclick={() => go(() => onproject?.())}
        >
          <span class="grid size-7 shrink-0 place-items-center rounded-lg bg-brand font-display text-[13px] font-bold text-brand-fg" aria-hidden="true">{workspaceInitial}</span>
          <span class="min-w-0 flex-1">
            <span class="block truncate font-display text-[12.5px] font-semibold text-fg-1">{projectName || 'Project'}</span>
            <span class="block font-mono text-[9px] font-medium tracking-[0.08em] text-fg-4 uppercase">Project workspace</span>
          </span>
          <ChevronRight class="size-3.5 shrink-0 text-fg-subtle" />
        </button>

        <button
          type="button"
          class="ui-press mt-2 flex min-h-11 w-full items-center gap-2 rounded-xl border border-white/[0.08] bg-surface-control px-3 text-left text-[12px] text-fg-4 transition-colors hover:border-white/[0.14] hover:text-fg-2"
          aria-label="Jump to a page or setting"
          onclick={() => go(() => onpalette?.())}
        >
          <Search class="size-3.5 shrink-0" />
          <span class="min-w-0 flex-1 truncate">Jump to a page or setting…</span>
          <kbd class="rounded border border-white/10 bg-white/[0.04] px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-4">⌘K</kbd>
        </button>

        <section class="mt-3">
          <div class="flex items-center justify-between px-1 pb-1.5">
            <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Project</h2>
            <span class="font-mono text-[9px] text-fg-subtle">{projectRows.length}</span>
          </div>
          <div class="flex flex-col gap-0.5">
            {#each projectRows as row (row.id)}
              {@render rowButton(row)}
            {/each}
          </div>
        </section>

        <section class="mt-3">
          <div class="flex items-center justify-between px-1 pb-1.5">
            <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Pages</h2>
            <span class="font-mono text-[9px] text-fg-subtle">{pageRows.length}</span>
          </div>
          <div class="flex flex-col gap-0.5">
            {#each pageRows as row (row.id)}
              {@render rowButton(row)}
            {/each}
          </div>
        </section>

        <SidebarApps />
        <section class="mt-3">
          <div class="flex items-center justify-between px-1 pb-1.5">
            <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Settings &amp; options</h2>
            <span class="font-mono text-[9px] text-fg-subtle">{settingsRows.length}</span>
          </div>
          <div class="flex flex-col gap-0.5">
            {#each settingsRows as row (row.id)}
              {@render rowButton(row)}
            {/each}
          </div>
        </section>

        {#if onpalette}
          <section class="mt-3">
            <div class="flex items-center justify-between px-1 pb-1.5">
              <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Commands</h2>
              <span class="font-mono text-[9px] text-fg-subtle">{commandRows.length}</span>
            </div>
            <div class="flex flex-col gap-0.5">
              {#each commandRows as row (row.id)}
                {@render rowButton(row)}
              {/each}
            </div>
          </section>
        {/if}
      </div>
    </nav>
  </aside>
{/if}

{#snippet rowButton(row: NavRow)}
  {@const RowIcon = row.icon}
  <button
    type="button"
    aria-current={row.active ? 'page' : undefined}
    disabled={row.disabled}
    class="ui-press flex min-h-11 w-full items-center gap-2.5 rounded-xl border px-2 py-1.5 text-left transition-colors {row.active
      ? 'border-brand/35 bg-surface-raised'
      : 'border-transparent hover:border-white/[0.06] hover:bg-surface-panel'} disabled:cursor-not-allowed disabled:opacity-50"
    onclick={() => { if (!row.disabled) go(row.onselect); }}
  >
    <span class="grid size-7 shrink-0 place-items-center rounded-lg {row.active ? 'bg-brand/15 text-accent-local-fg' : 'bg-surface-panel text-fg-4'}">
      <RowIcon class="size-[15px]" />
    </span>
    <span class="min-w-0 flex-1">
      <span class="block truncate font-display text-[12px] font-medium {row.active ? 'text-accent-local-fg' : 'text-fg-1'}">{row.title}</span>
      {#if row.desc}
        <span class="block truncate text-[10px] leading-4 text-fg-4">{row.desc}</span>
      {/if}
    </span>
    {#if row.dot}
      <span class="size-1.5 shrink-0 rounded-full {row.dot === 'green' ? 'bg-status-done-strong' : 'bg-brand'}" aria-hidden="true"></span>
    {/if}
    <ChevronRight class="size-3.5 shrink-0 {row.active ? 'text-accent-local-fg' : 'text-fg-subtle'}" />
  </button>
{/snippet}
