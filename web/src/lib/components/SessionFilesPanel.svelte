<script lang="ts">
  import { api } from '$lib/api';
  import type { SessionFileEntry, SessionFiles } from '$lib/api/types';
  import { collapse } from '$lib/motion';
  import {
    ScrollArea,
    ScrollAreaContent,
    ScrollAreaScrollbar,
    ScrollAreaThumb,
    ScrollAreaViewport
  } from '@ui-sdk/svelte/scroll-area';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import FileText from '@lucide/svelte/icons/file-text';
  import FilePlus from '@lucide/svelte/icons/file-plus';
  import FileMinus from '@lucide/svelte/icons/file-minus';
  import GitBranch from '@lucide/svelte/icons/git-branch';
  import EmptyState from './EmptyState.svelte';

  let { sessionId, status = '' }: { sessionId: string; status?: string } = $props();
  let source = $state<'session' | 'working_tree'>('session');
  let data = $state<SessionFiles | null>(null);
  let loading = $state(false);
  let error = $state('');
  let expanded = $state<Set<string>>(new Set());
  let seq = 0;

  const sources: { value: 'session' | 'working_tree'; label: string }[] = [
    { value: 'session', label: 'Session' },
    { value: 'working_tree', label: 'Working tree' }
  ];

  $effect(() => {
    const id = sessionId;
    const pick = source;
    void status;
    if (!id) {
      data = null;
      return;
    }
    let live = true;
    const ticket = ++seq;
    loading = true;
    error = '';
    expanded = new Set();
    api
      .sessionFiles(id, pick)
      .then((loaded) => {
        if (!live || ticket !== seq) return;
        data = loaded;
      })
      .catch((cause) => {
        if (!live || ticket !== seq) return;
        data = null;
        error = cause instanceof Error ? cause.message : String(cause);
      })
      .finally(() => {
        if (live && ticket === seq) loading = false;
      });
    return () => {
      live = false;
    };
  });

  function toggle(path: string) {
    expanded = new Set(expanded.has(path) ? [...expanded].filter((key) => key !== path) : [...expanded, path]);
  }

  const badge = (status: string) => {
    const kind = status.trim().toUpperCase().slice(0, 1);
    if (kind === 'A') return { label: 'A', cls: 'bg-status-done/15 text-status-done border-status-done/30' };
    if (kind === 'D') return { label: 'D', cls: 'bg-status-failed/15 text-status-failed border-status-failed/30' };
    if (kind === 'R') return { label: 'R', cls: 'bg-status-warn/15 text-status-warn border-status-warn/30' };
    return { label: kind || 'M', cls: 'bg-status-warn/15 text-status-warn border-status-warn/30' };
  };
  const lines = (diff: string) => String(diff ?? '').split('\n');
  const lineClass = (line: string) => {
    if (line.startsWith('+++') || line.startsWith('---') || line.startsWith('diff --git')) return 'text-fg-3';
    if (line.startsWith('@@')) return 'diff-hunk';
    if (line.startsWith('+')) return 'diff-add';
    if (line.startsWith('-')) return 'diff-del';
    return '';
  };
  const fileIcon = (entry: SessionFileEntry) => {
    const kind = entry.status.trim().toUpperCase().slice(0, 1);
    if (kind === 'A') return FilePlus;
    if (kind === 'D') return FileMinus;
    return FileText;
  };
</script>

<div class="flex min-w-0 flex-col gap-3 p-3" data-testid="session-files-panel">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="inline-flex rounded-xl bg-surface-input p-1" role="group" aria-label="File source">
      {#each sources as item (item.value)}
        <button
          type="button"
          class="ui-press rounded-lg px-3 py-1.5 text-[12px] font-medium transition-colors {source === item.value
            ? 'bg-surface-badge text-accent-local-fg shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
            : 'text-fg-soft hover:text-fg-2'}"
          aria-pressed={source === item.value}
          onclick={() => (source = item.value)}
        >
          {item.label}
        </button>
      {/each}
    </div>
    {#if data}
      <span class="font-mono text-[10.5px] tracking-wide text-fg-soft uppercase">
        {data.files.length} file{data.files.length === 1 ? '' : 's'}
      </span>
    {/if}
  </div>

  {#if loading && !data}
    <div class="flex flex-col gap-2" aria-label="Loading files">
      {#each [0, 1, 2] as row (row)}
        <div class="skeleton-shimmer h-11 rounded-2xl border border-white/[0.08] bg-surface-card"></div>
      {/each}
    </div>
  {:else if error}
    <p class="rounded-xl border border-status-failed/30 bg-status-failed/8 px-3 py-2 text-[12px] text-status-failed" role="alert">
      {error}
    </p>
  {:else if data && !data.isGitRepo && source === 'working_tree'}
    <div class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-surface-card/60 px-4 py-8 text-center">
      <GitBranch class="size-5 text-fg-4" />
      <p class="text-[13px] font-medium text-fg-2">Not a git repository</p>
      <p class="text-[11.5px] text-fg-4">Working tree changes need a git repository in this Project root.</p>
    </div>
  {:else if data && data.files.length === 0}
    <div class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-surface-card/60 px-4 py-8 text-center">
      <FileText class="size-5 text-fg-4" />
      <p class="text-[13px] font-medium text-fg-2">
        {source === 'session' ? 'No files edited in this session yet' : 'Working tree is clean'}
      </p>
      <p class="text-[11.5px] text-fg-4">
        {source === 'session' ? 'Files touched by tools in this Session appear here.' : 'No uncommitted changes in this repository.'}
      </p>
    </div>
  {:else if data}
    <ScrollArea type="auto" class="relative overflow-hidden">
      <ScrollAreaViewport
        role="region"
        aria-label="Modified files"
        class="max-h-[220px] w-full overflow-x-hidden overflow-y-auto overscroll-contain pr-1"
      >
        <ScrollAreaContent class="min-w-full">
          <ul class="flex flex-col gap-2">
            {#each data.files as entry (entry.path)}
              {@const tone = badge(entry.status)}
              {@const EntryIcon = fileIcon(entry)}
              {@const open = expanded.has(entry.path)}
              <li
                class="overflow-hidden rounded-2xl border bg-surface-card transition-colors {open
                  ? 'border-brand/30'
                  : 'border-white/[0.08] hover:border-white/[0.14]'}"
              >
                <button
                  type="button"
                  class="ui-press flex w-full items-center gap-2.5 px-3 py-2.5 text-left transition-colors hover:bg-surface-hover"
                  aria-expanded={open}
                  onclick={() => toggle(entry.path)}
                >
                  <ChevronRight class="size-3.5 shrink-0 text-fg-soft transition-transform duration-[var(--dur-fast)] {open ? 'rotate-90' : ''}" />
                  <EntryIcon class="size-3.5 shrink-0 text-fg-soft" />
                  <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-1" title={entry.path}>
                    {entry.path}
                  </span>
                  <span class="shrink-0 font-mono text-[11px] text-status-done-fg tabular-nums">+{entry.added}</span>
                  <span class="shrink-0 font-mono text-[11px] text-failed-fg-soft tabular-nums">-{entry.removed}</span>
                  <span class="shrink-0 rounded-md border px-1.5 py-0.5 font-mono text-[10px] font-semibold {tone.cls}">{tone.label}</span>
                </button>
                {#if open}
                  <div class="border-t border-white/[0.07] bg-sidebar" transition:collapse|global>
                    {#if entry.diff}
                      <ScrollArea type="auto" class="relative overflow-hidden">
                        <ScrollAreaViewport
                          role="region"
                          aria-label={`Diff for ${entry.path}`}
                          class="max-h-[340px] w-full overflow-x-auto overflow-y-auto overscroll-contain"
                        >
                          <ScrollAreaContent class="min-w-full px-3 py-2 font-mono text-[11px] leading-[18px]">
                            {#each lines(entry.diff) as line, i (i)}
                              <div class="whitespace-pre {lineClass(line)}">{line || ' '}</div>
                            {/each}
                          </ScrollAreaContent>
                        </ScrollAreaViewport>
                        <ScrollAreaScrollbar
                          orientation="vertical"
                          class="pointer-events-auto absolute top-1 right-1 bottom-1 z-10 flex w-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
                        >
                          <ScrollAreaThumb class="relative flex-1 rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]" />
                        </ScrollAreaScrollbar>
                      </ScrollArea>
                      {#if entry.truncated}
                        <p class="border-t border-white/[0.07] px-3 py-1.5 text-[11px] text-status-warn">
                          Diff truncated for this view.
                        </p>
                      {/if}
                    {:else}
                      <p class="px-3 py-2 text-[12px] text-fg-4">No diff recorded for this file.</p>
                    {/if}
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        </ScrollAreaContent>
      </ScrollAreaViewport>
      <ScrollAreaScrollbar
        orientation="vertical"
        class="pointer-events-auto absolute top-1 right-1 bottom-1 z-10 flex w-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
      >
        <ScrollAreaThumb class="relative flex-1 rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]" />
      </ScrollAreaScrollbar>
    </ScrollArea>
  {:else}
<EmptyState icon={FileText} title="No files edited in this session yet" description="Edited files appear here as the Session works." />
  {/if}
</div>
