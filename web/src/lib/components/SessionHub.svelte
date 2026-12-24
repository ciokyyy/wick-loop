<script lang="ts">
  import type { Component } from 'svelte';
  import Activity from '@lucide/svelte/icons/activity';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Code from '@lucide/svelte/icons/code';
  import Database from '@lucide/svelte/icons/database';
  import FileText from '@lucide/svelte/icons/file-text';
  import Gauge from '@lucide/svelte/icons/gauge';
  import List from '@lucide/svelte/icons/list';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import Plus from '@lucide/svelte/icons/plus';
  import Plug from '@lucide/svelte/icons/plug';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import Search from '@lucide/svelte/icons/search';
  import SettingsIcon from '@lucide/svelte/icons/settings';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Wrench from '@lucide/svelte/icons/wrench';
  import { blockOutgoingLayer, fadeAt, restoreIncomingLayer, rise } from '$lib/motion';
  import QuotaLine from './QuotaLine.svelte';

  type PanelInfo = { icon?: Component; externalPluginId?: string };
  type HubTab = { id: string; title: string; panel?: PanelInfo };
  type NavTarget = 'prompts' | 'skills' | 'plugins' | 'settings' | 'providers' | 'usage' | 'status';
  type NavRow = {
    id: string;
    title: string;
    desc?: string;
    icon: Component;
    active?: boolean;
    dot?: 'brand' | 'green';
    onselect: () => void;
  };

  let {
    projectName = '',
    tabs = [],
    activeId = null,
    used = null,
    contextSize = 0,
    usageEnabled = false,
    statusEnabled = false,
    provider = null,
    working = false,
    onselect,
    onnavigate,
    onproject,
    onnew,
    onpalette
  }: {
    projectName?: string;
    tabs?: HubTab[];
    activeId?: string | null;
    used?: number | null;
    contextSize?: number;
    usageEnabled?: boolean;
    statusEnabled?: boolean;
    provider?: string | null;
    working?: boolean;
    onselect: (id: string) => void;
    onnavigate?: (view: NavTarget) => void;
    onproject?: () => void;
    onnew?: () => void;
    onpalette?: () => void;
  } = $props();

  function formatTokens(value: number) {
    if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1).replace(/\.0$/, '')}m`;
    if (value >= 1000) return `${Math.round(value / 1000)}k`;
    return String(Math.round(value));
  }

  const currentActive = $derived(!activeId || activeId === 'core.hub' ? 'session' : activeId);
  const contextText = $derived.by(() => {
    if (used == null || !contextSize) return 'Context window';
    const pct = Math.round((used / contextSize) * 100);
    return `${pct}% · ${formatTokens(used)} / ${formatTokens(contextSize)} tokens`;
  });
  const sessionRows = $derived.by(() => {
    const rows: NavRow[] = [
      {
        id: 'session',
        title: 'Session',
        desc: 'Chat & timeline',
        icon: MessageSquare,
        active: currentActive === 'session',
        dot: currentActive === 'session' ? 'brand' : undefined,
        onselect: () => onselect('session')
      }
    ];
    for (const tab of tabs) {
      let icon: Component = Plug;
      let desc = 'Open panel';
      if (tab.id === 'core.context') {
        icon = Gauge;
        desc = contextText;
      } else if (tab.id === 'core.files') {
        icon = FileText;
        desc = 'Session files';
      } else if (tab.id === 'core.spec') {
        icon = List;
        desc = 'Stages & build';
      } else if (tab.id === 'core.cache') {
        icon = Database;
        desc = 'Prompt cache';
      } else if (tab.panel) {
        icon = tab.panel.icon ?? Plug;
        if (tab.panel.externalPluginId === 'wickslate') {
          desc = 'Wickslate';
        } else if (tab.id === 'docs') {
          desc = 'Specs & Issues';
        } else {
          desc = 'Plugin panel';
        }
      }
      rows.push({
        id: tab.id,
        title: tab.title,
        desc,
        icon,
        active: currentActive === tab.id,
        onselect: () => onselect(tab.id)
      });
    }
    return rows;
  });
  const pageRows = $derived<NavRow[]>([
    { id: 'prompts', title: 'Prompts', icon: Sparkles, onselect: () => onnavigate?.('prompts') },
    { id: 'skills', title: 'Skills', icon: Code, onselect: () => onnavigate?.('skills') },
    { id: 'plugins', title: 'Plugins', icon: Puzzle, onselect: () => onnavigate?.('plugins') }
  ]);
  const settingsRows = $derived.by(() => {
    const rows: NavRow[] = [
      { id: 'project', title: 'Project settings', icon: Wrench, onselect: () => onproject?.() },
      { id: 'settings', title: 'Preferences', icon: SettingsIcon, onselect: () => onnavigate?.('settings') },
      { id: 'providers', title: 'Providers', icon: Plug, onselect: () => onnavigate?.('providers') }
    ];
    if (usageEnabled) {
      rows.push({ id: 'usage', title: 'Usage', icon: ChartColumn, onselect: () => onnavigate?.('usage') });
    }
    if (statusEnabled) {
      rows.push({ id: 'status', title: 'Status', icon: Activity, dot: 'green', onselect: () => onnavigate?.('status') });
    }
    return rows;
  });
</script>

<nav
  aria-label="Menu"
  class="flex h-full min-h-0 flex-1 flex-col bg-sidebar"
  in:rise|global={{ step: 'fast' }}
  out:fadeAt|global={{ step: 'instant' }}
  onoutrostart={blockOutgoingLayer}
  onintrostart={restoreIncomingLayer}
>
  <div class="min-h-0 flex-1 overflow-y-auto px-3 pt-2.5 pb-4">
    <button
      type="button"
      class="ui-press flex min-h-11 w-full items-center gap-2.5 rounded-2xl border border-brand/25 bg-surface-selected px-2.5 text-left transition-colors hover:border-brand/40"
      onclick={() => onproject?.()}
    >
      <span class="grid size-7 shrink-0 place-items-center rounded-lg bg-brand font-display text-[13px] font-bold text-brand-fg" aria-hidden="true">{(projectName || 'W').charAt(0).toUpperCase()}</span>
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
      onclick={() => onpalette?.()}
    >
      <Search class="size-3.5 shrink-0" />
      <span class="min-w-0 flex-1 truncate">Jump to a page or setting…</span>
      <kbd class="rounded border border-white/10 bg-white/[0.04] px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-4">⌘K</kbd>
    </button>

    {#if provider && usageEnabled}
      <div class="mt-3 empty:hidden sm:hidden">
        <QuotaLine {provider} {working} variant="row" />
      </div>
    {/if}
    <section class="mt-3">
      <div class="flex items-center justify-between px-1 pb-1.5">
        <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Session pages</h2>
        <span class="font-mono text-[9px] text-fg-subtle">{sessionRows.length}</span>
      </div>
      <div class="flex flex-col gap-0.5">
        {#each sessionRows as row (row.id)}
          {@render rowButton(row, true)}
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
          {@render rowButton(row, false)}
        {/each}
      </div>
    </section>

    <section class="mt-3">
      <div class="flex items-center justify-between px-1 pb-1.5">
        <h2 class="font-mono text-[9px] font-medium tracking-[0.12em] text-fg-subtle uppercase">Settings &amp; options</h2>
        <span class="font-mono text-[9px] text-fg-subtle">{settingsRows.length}</span>
      </div>
      <div class="flex flex-col gap-0.5">
        {#each settingsRows as row (row.id)}
          {@render rowButton(row, false)}
        {/each}
      </div>
    </section>
  </div>

  <div class="shrink-0 border-t border-white/[0.07] bg-sidebar px-3 pt-2 pb-3">
    <button
      type="button"
      class="ui-press flex min-h-11 w-full items-center justify-center gap-2 rounded-xl bg-brand px-4 font-display text-[13px] font-semibold text-brand-fg shadow-[0_8px_20px_-10px_rgba(235,83,36,0.9)] transition-colors hover:bg-brand-strong"
      onclick={() => onnew?.()}
    >
      <Plus class="size-4" />
      New session
    </button>
  </div>
</nav>

{#snippet rowButton(row: NavRow, detailed: boolean)}
  {@const RowIcon = row.icon}
  <button
    type="button"
    aria-current={row.active ? 'page' : undefined}
    class="ui-press flex min-h-11 w-full items-center gap-2.5 rounded-xl border px-2 py-1.5 text-left transition-colors {row.active
      ? 'border-brand/35 bg-surface-raised'
      : 'border-transparent hover:border-white/[0.06] hover:bg-surface-panel'}"
    onclick={row.onselect}
  >
    <span class="grid size-7 shrink-0 place-items-center rounded-lg {row.active ? 'bg-brand/15 text-accent-local-fg' : 'bg-surface-panel text-fg-4'}">
      <RowIcon class="size-[15px]" />
    </span>
    <span class="min-w-0 flex-1">
      <span class="block truncate font-display text-[12px] font-medium {row.active ? 'text-accent-local-fg' : 'text-fg-1'}">{row.title}</span>
      {#if detailed && row.desc}
        <span class="block truncate text-[10px] leading-4 text-fg-4">{row.desc}</span>
      {/if}
    </span>
    {#if row.dot}
      <span class="size-1.5 shrink-0 rounded-full {row.dot === 'green' ? 'bg-status-done-strong' : 'bg-brand'}" aria-hidden="true"></span>
    {/if}
    <ChevronRight class="size-3.5 shrink-0 {row.active ? 'text-accent-local-fg' : 'text-fg-subtle'}" />
  </button>
{/snippet}
