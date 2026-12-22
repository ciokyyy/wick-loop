<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import {
    diffLineKind,
    hasAnsi,
    highlightAnsi,
    highlightCode,
    highlightDiff,
    highlightJson
  } from '$lib/highlight';

  const MAX_LINES = 2000;
  const MAX_CHARS = 200_000;
  const HEADER = /^\s*(\d+)\s*→/;
  const CODE_PATH = /\.(?:ts|tsx|js|jsx|svelte|rs|go|py|sh|css|html|toml|ya?ml|c|h|cpp|java)$/i;

  let {
    text = '',
    path = '',
    language = '',
    start = 1,
    embedded = false
  }: { text?: string; path?: string; language?: string; start?: number; embedded?: boolean } = $props();

  const raw = $derived(String(text ?? ''));
  const isDiff = $derived(
    language === 'diff' || /^(?:diff --git|--- |\+\+\+ |@@ -\d+)/m.test(raw) || /\.(?:diff|patch)$/.test(path)
  );
  const rows = $derived(
    raw.split('\n').map((line) => {
      const hit = HEADER.exec(line);
      return hit ? { no: hit[1], body: line.slice(hit[0].length) } : { no: '', body: line };
    })
  );
  const tooBig = $derived(raw.length > MAX_CHARS || rows.length > MAX_LINES);
  const lang = $derived(tooBig ? '' : language || (isDiff ? 'diff' : CODE_PATH.test(path) ? 'code' : ''));
  const barLabel = $derived(path ? (path.split('/').pop() ?? 'output') : lang || 'output');

  let copied = $state(false);
  async function copy() {
    try {
      await navigator.clipboard?.writeText(raw);
    } catch {}
    copied = true;
    toast.success('Copied');
    setTimeout(() => (copied = false), 1200);
  }

  function rowClass(body: string): string {
    if (!isDiff) return '';
    const kind = diffLineKind(body);
    return kind === 'add' ? 'diff-add' : kind === 'del' ? 'diff-del' : kind === 'hunk' ? 'diff-hunk' : '';
  }

  function tokens(body: string) {
    if (isDiff) return highlightDiff(body);
    if (hasAnsi(body)) return highlightAnsi(body);
    if (lang === 'json') return highlightJson(body);
    if (lang) return highlightCode(body);
    return null;
  }
</script>

<div
  class="min-w-0 {embedded
    ? ''
    : 'overflow-hidden rounded-xl border border-white/[0.09] bg-code-bg shadow-[inset_0_1px_0_rgba(255,255,255,0.04)]'}"
>
  {#if !embedded}
    <div
      class="flex items-center justify-between gap-2.5 border-b border-white/[0.07] bg-surface-toolbar px-3 py-2"
      data-testid="tool-body-bar"
    >
      <span class="min-w-0 truncate font-mono text-[12px] font-medium text-fg-1">{barLabel}</span>
      <button
        type="button"
        class="shrink-0 rounded-md border border-white/[0.1] bg-surface-action px-2 py-0.5 font-mono text-[10px] text-fg-action transition-colors hover:bg-surface-action-hover"
        data-testid="copy-output"
        aria-label="Copy output"
        onclick={copy}
      >
        {copied ? '\u2713 Copied' : 'Copy'}
      </button>
    </div>
  {/if}
  <div class={embedded ? '' : 'px-3 py-2.5'}>
    {#each rows as row, index (index)}
      {@const pieces = tokens(row.body)}
      {@const no = row.no || (embedded || isDiff || !lang ? '' : String(start + index))}
      <div class="tool-line flex gap-2 whitespace-pre-wrap font-mono text-[12px] leading-[1.6] {rowClass(row.body)}" data-language={lang}>
        {#if no}<span class="tool-gutter shrink-0 tabular-nums">{no}</span>{/if}
        <span class="min-w-0 flex-1">
          {#if pieces}{#each pieces as piece, p (p)}{#if piece.cls}<span class={piece.cls}>{piece.text}</span>{:else}{piece.text}{/if}{/each}{:else}{row.body}{/if}
        </span>
      </div>
    {/each}
  </div>
</div>

<style>
  .diff-hunk {
    background-color: var(--diff-hunk-bg);
    color: var(--diff-hunk-fg);
  }
  .diff-del {
    background-color: var(--diff-del-bg);
    color: var(--failed-fg-soft);
  }
  .diff-add {
    background-color: var(--diff-add-bg);
    color: var(--diff-add-fg);
  }
</style>
