<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    files: z
      .array(
        z
          .object({
            path: z.string().min(1),
            before: z.string().optional(),
            after: z.string().optional(),
            diff: z.string().optional(),
            language: z.string().optional()
          })
          .refine((file) => file.diff !== undefined || file.before !== undefined || file.after !== undefined, {
            message: 'CodeDiff file needs diff, before or after'
          })
      )
      .min(1)
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';
  import { diffLineKind, highlightDiff } from '$lib/highlight';
  import { unifiedDiff } from './codeDiff';

  let { props }: ComponentRenderProps<typeof schema> = $props();
  const files = $derived(Array.isArray(props.files) ? props.files : []);

  function diffText(file: (typeof files)[number]) {
    if (file.diff) return file.diff.replace(/\n$/, '');
    return unifiedDiff(file.before ?? '', file.after ?? '', file.path);
  }

  function rowClass(line: string) {
    const kind = diffLineKind(line);
    return kind === 'add' ? 'diff-add' : kind === 'del' ? 'diff-del' : kind === 'hunk' ? 'diff-hunk' : '';
  }
</script>

<div class="flex min-w-0 flex-col gap-2.5" data-testid="code-diff">
  <div class="font-mono text-[10px] tracking-[0.1em] text-fg-4 uppercase">Proposed changes</div>
  {#each files as file, index (index)}
    {@const lines = diffText(file).split('\n')}
    <div class="min-w-0 overflow-hidden rounded-xl border border-white/[0.09] bg-[#0B0D14]">
      <div class="flex items-center justify-between gap-2 border-b border-white/[0.07] bg-[#141824] px-3 py-2">
        <span class="min-w-0 truncate font-mono text-[12px] font-medium text-[#F3F4F8]">{file.path}</span>
        {#if file.language}
          <span class="shrink-0 font-mono text-[10px] tracking-[0.08em] text-fg-4 uppercase">{file.language}</span>
        {/if}
      </div>
      <div class="overflow-x-auto px-3 py-2.5">
        {#each lines as line, lineIndex (lineIndex)}
          <div class="flex whitespace-pre font-mono text-[12px] leading-[1.6] {rowClass(line)}" data-diff-line>
            <span class="min-w-0 flex-1">
              {#each highlightDiff(line) as piece, p (p)}{#if piece.cls}<span class={piece.cls}>{piece.text}</span>{:else}{piece.text}{/if}{/each}
            </span>
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .diff-hunk {
    background-color: #182236;
    color: #93c5fd;
  }
  .diff-del {
    background-color: #2b161a;
    color: #fca5a5;
  }
  .diff-add {
    background-color: #122920;
    color: #6ee7b7;
  }
</style>
