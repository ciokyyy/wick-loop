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
  const barLabel = $derived(path ? (path.split('/').pop() ?? 'output') : lang === 'diff' ? 'diff' : lang || 'output');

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
    : 'tool-body overflow-hidden rounded-xl border border-border bg-surface-0/95 shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]'}"
>
  {#if !embedded}
    <div class="tool-body-bar" data-testid="tool-body-bar">
      <span class="flex min-w-0 items-center gap-2">
        <span class="truncate">{barLabel}</span>
        {#if lang}<span class="rounded border border-border bg-surface-2 px-1.5 py-0.5 text-[10px] normal-case tracking-normal text-fg-4">{lang}</span>{/if}
      </span>
      <button type="button" class="tool-body-copy" data-testid="copy-output" aria-label="Copy output" onclick={copy}>
        {copied ? '\u2713 Copied' : 'Copy'}
      </button>
    </div>
  {/if}
  <div class={embedded ? '' : 'px-3 py-2'}>
    {#each rows as row, index (index)}
      {@const pieces = tokens(row.body)}
      {@const no = row.no || (embedded || isDiff || !lang ? '' : String(start + index))}
      <div class="tool-line flex gap-2 whitespace-pre-wrap font-mono text-xs leading-5 {rowClass(row.body)}" data-language={lang}>
        {#if no}<span class="tool-gutter shrink-0 tabular-nums">{no}</span>{/if}
        <span class="min-w-0 flex-1">
          {#if pieces}{#each pieces as piece, p (p)}{#if piece.cls}<span class={piece.cls}>{piece.text}</span>{:else}{piece.text}{/if}{/each}{:else}{row.body}{/if}
        </span>
      </div>
    {/each}
  </div>
</div>
