<script lang="ts">
  import type { TurnFile } from '$lib/toolRuns';
  import FileCode2 from '@lucide/svelte/icons/file-code-2';
  import FileText from '@lucide/svelte/icons/file-text';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';

  let { files }: { files: TurnFile[] } = $props();
  let showAll = $state(false);
  const added = $derived(files.reduce((sum, file) => sum + file.added, 0));
  const removed = $derived(files.reduce((sum, file) => sum + file.removed, 0));
  const shown = $derived(showAll ? files : files.slice(0, 8));

  const CODE = /\.(?:ts|tsx|js|jsx|svelte|rs|go|py|sh|css|html|json|toml|ya?ml)$/i;
  const base = (path: string) => path.split('/').pop() ?? path;
  const dir = (path: string) => {
    const parts = path.split('/');
    parts.pop();
    return parts.length ? `${parts.join('/')}/` : '';
  };
  const tint = (path: string) =>
    /\.svelte$/i.test(path)
      ? 'text-accent-local-fg bg-brand/10'
      : /\.(?:ts|tsx|js|jsx)$/i.test(path)
        ? 'text-tool-read-fg bg-accent-global/10'
        : 'text-fg-neutral bg-white/[0.06]';
</script>

<details
  class="group/turn-files mt-2.5 min-w-0 overflow-hidden rounded-xl border border-white/[0.08] bg-surface-card shadow-[inset_0_1px_0_rgba(255,255,255,0.04)]"
  data-testid="turn-files"
>
  <summary
    class="flex min-h-9 cursor-pointer list-none items-center gap-2 px-3 py-2 text-[12px] font-medium text-fg-1 [&::-webkit-details-marker]:hidden"
  >
    <span class="flex size-4 shrink-0 items-center justify-center rounded-full bg-status-done/15 text-[10px] text-status-done-fg" aria-hidden="true">✓</span>
    <span class="min-w-0 flex-1 truncate">Updated {files.length} {files.length === 1 ? 'file' : 'files'}</span>
    <span class="shrink-0 font-mono text-[10.5px] tabular-nums">
      <span class="text-status-done-fg">+{added}</span>
      <span class="ml-1 text-failed-fg-soft">−{removed}</span>
    </span>
    <ChevronDown class="size-3.5 shrink-0 text-fg-4 transition-transform group-open/turn-files:rotate-180" />
  </summary>
  <div class="divide-y divide-white/[0.06] border-t border-white/[0.06]">
    {#each shown as file (file.path)}
      <div class="flex min-h-11 min-w-0 items-center gap-2.5 px-3 py-2" data-testid="turn-file">
        <span class="flex size-7 shrink-0 items-center justify-center rounded-lg {tint(file.path)}">
          {#if CODE.test(file.path)}
            <FileCode2 class="size-3.5" />
          {:else}
            <FileText class="size-3.5" />
          {/if}
        </span>
        <span class="min-w-0 flex-1">
          <span class="block truncate font-mono text-[12px] font-medium text-fg-1">{base(file.path)}</span>
          {#if dir(file.path)}
            <span class="block truncate font-mono text-[10px] text-fg-4">{dir(file.path)}</span>
          {/if}
        </span>
        <span class="shrink-0 font-mono text-[10.5px] tabular-nums">
          <span class="text-status-done-fg">+{file.added}</span>
          <span class="ml-1 text-failed-fg-soft">−{file.removed}</span>
        </span>
      </div>
    {/each}
    {#if files.length > 8 && !showAll}
      <button
        type="button"
        class="flex min-h-9 w-full items-center justify-center px-3 py-2 text-[12px] font-medium text-fg-3 transition-colors hover:bg-white/[0.04] hover:text-fg-1"
        onclick={() => (showAll = true)}
      >
        Show all
      </button>
    {/if}
  </div>
</details>
