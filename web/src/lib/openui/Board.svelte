<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    page: z.string(),
    board: z.string(),
    title: z.string().optional(),
    height: z.number().optional()
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';
  import { getContext } from 'svelte';
  import { wickslateEmbedUrl } from '$lib/issues';
  import { ISSUE_CONTEXT, issueContextDefaults, type IssueOpenContext } from './issueContext';

  let { props }: ComponentRenderProps<typeof schema> = $props();
  const issue = getContext<IssueOpenContext>(ISSUE_CONTEXT) ?? issueContextDefaults();
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let message = $state('');
  let title = $state('');
  let controller: AbortController | null = null;

  function safe(value: string) {
    return value.length > 0 && !value.includes('/') && !value.includes('\\') && !value.includes('..');
  }

  function clampHeight(value: number | undefined) {
    if (typeof value !== 'number' || !Number.isFinite(value)) return 420;
    return Math.min(800, Math.max(200, Math.round(value)));
  }

  $effect(() => {
    const page = props.page;
    const board = props.board;
    const projectId = issue.projectId;
    const enabled = issue.wickslateEnabled;
    const wantedTitle = props.title ?? '';
    controller?.abort();
    controller = new AbortController();
    title = wantedTitle;
    if (!enabled) {
      status = 'error';
      message = 'Wickslate plugin is disabled.';
      return;
    }
    if (!projectId) {
      status = 'error';
      message = 'No active project for this board.';
      return;
    }
    if (!safe(page) || !safe(board)) {
      status = 'error';
      message = 'Invalid board reference.';
      return;
    }
    status = 'loading';
    message = '';
    const signal = controller.signal;
    const controllerForEffect = controller;
    void (async () => {
      try {
        const res = await fetch(
          `/ext/wickslate/api/projects/${encodeURIComponent(projectId)}/pages/${encodeURIComponent(page)}`,
          { signal }
        );
        if (!res.ok) throw new Error(`Page ${page} is unavailable (${res.status}).`);
        const data = (await res.json()) as {
          boards?: { id?: string; title?: string; error?: { file?: string; line?: number; rule?: string } }[];
        };
        const found = Array.isArray(data.boards) ? data.boards.find((item) => item?.id === board) : undefined;
        if (!found) throw new Error(`Board ${board} was not found on page ${page}.`);
        if (found.error) {
          const where = [found.error.file, found.error.line].filter((part) => part !== undefined).join(':');
          throw new Error(`Board ${board} could not be rendered${where ? ` (${where})` : ''}: ${found.error.rule ?? 'invalid board'}.`);
        }
        if (signal.aborted || controller !== controllerForEffect) return;
        title = wantedTitle || found.title || `${page}/${board}`;
        status = 'ready';
      } catch (error) {
        if (signal.aborted || controller !== controllerForEffect) return;
        status = 'error';
        message = error instanceof Error ? error.message : String(error);
      }
    })();
    return () => controllerForEffect.abort();
  });

  function openEditor() {
    const page = props.page;
    const board = props.board;
    if (!safe(page) || !safe(board)) return;
    if (issue.openEditor) issue.openEditor(page, board);
    else {
      window.dispatchEvent(
        new CustomEvent('wick:open-wickslate', {
          detail: { projectId: issue.projectId, page, board }
        })
      );
    }
  }
</script>

<div class="min-w-0 overflow-hidden rounded-xl border border-white/[0.08] bg-[#11141D]" data-testid="wickslate-board">
  <button
    type="button"
    class="flex w-full items-center justify-between gap-2 border-b border-white/[0.07] bg-[#141824] px-3 py-2 text-left transition-colors hover:bg-[#1B2030]"
    onclick={openEditor}
    aria-label={`Open ${props.page}/${props.board} in Editor`}
  >
    <span class="min-w-0 truncate font-mono text-[11.5px] text-fg-1">
      {title || `${props.page}/${props.board}`}
    </span>
    <span class="flex shrink-0 items-center gap-2 font-mono text-[9.5px] tracking-[0.08em] text-fg-4 uppercase">
      <span>Read-only</span>
      <span class="text-[#EEA78C]">Open in Editor</span>
    </span>
  </button>
  {#if status === 'error'}
    <div class="p-3 text-[12.5px] text-failed-fg" role="alert" data-testid="wickslate-board-error">{message}</div>
  {:else if status === 'ready'}
    <iframe
      src={wickslateEmbedUrl(issue.projectId, props.page, props.board)}
      sandbox="allow-scripts"
      title={`Wickslate board ${props.page}/${props.board}`}
      style={`height: ${clampHeight(props.height)}px`}
      class="block w-full border-0 bg-[#090a0f]"
      data-testid="wickslate-board-iframe"
    ></iframe>
  {:else}
    <div class="p-3 font-mono text-[11.5px] text-fg-3" role="status">Loading board…</div>
  {/if}
</div>
