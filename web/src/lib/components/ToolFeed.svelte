<script lang="ts">
  import { collapse, staggerDelay } from '$lib/motion';
  import { compactFeed } from '$lib/compactFeed';
  import ToolBody from './ToolBody.svelte';
  import FileIcon from './FileIcon.svelte';
  import { bareName, family, primaryArg } from '$lib/toolfeed';
  import type { ToolRun } from '$lib/toolRuns';
  import { highlightShell } from '$lib/highlight';
  import Code2 from '@lucide/svelte/icons/code-2';
  import FileSearch from '@lucide/svelte/icons/file-search';
  import FileText from '@lucide/svelte/icons/file-text';
  import Globe from '@lucide/svelte/icons/globe';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Terminal from '@lucide/svelte/icons/terminal';

  let {
    runs,
    options = {},
    liveThinking = true,
    omitRun = undefined
  }: { runs: ToolRun[]; options?: Record<string, unknown>; liveThinking?: boolean; omitRun?: ToolRun } = $props();

  const TOOL_ICONS: Record<string, typeof Terminal> = {
    bash: Terminal,
    edit: Pencil,
    read: FileText,
    grep: FileSearch,
    thinking: Sparkles,
    execute: Code2,
    web: Globe,
    mcp: Globe,
    compress: Code2,
    agent: Sparkles
  };
  const VERB: Record<string, { label: string; tone: string; icon: string }> = {
    execute: { label: 'EXEC', tone: 'bg-[#1B2030] text-[#C6CCE0]', icon: 'execute' },
    read: { label: 'READ', tone: 'bg-[#60A5FA]/12 text-[#7BB8FF]', icon: 'read' },
    bash: { label: 'BASH', tone: 'bg-[#3ECF8E]/12 text-[#5CE0A4]', icon: 'bash' },
    edit: { label: 'EDIT', tone: 'bg-[#FBBF24]/15 text-[#FCD34D]', icon: 'edit' },
    grep: { label: 'GREP', tone: 'bg-[#C792EA]/14 text-[#D8B4FE]', icon: 'grep' },
    find: { label: 'FIND', tone: 'bg-[#C792EA]/14 text-[#D8B4FE]', icon: 'grep' },
    web: { label: 'WEB', tone: 'bg-[#56D4DD]/14 text-[#67E8F9]', icon: 'web' },
    mcp: { label: 'MCP', tone: 'bg-[#56D4DD]/14 text-[#67E8F9]', icon: 'mcp' },
    agent: { label: 'AGENT', tone: 'bg-[#B392F0]/14 text-[#C4B5FD]', icon: 'agent' },
    thinking: { label: 'THINK', tone: 'bg-[#B392F0]/14 text-[#C4B5FD]', icon: 'thinking' },
    compress: { label: 'FOLD', tone: 'bg-[#9D8CFF]/15 text-[#C4B5FD]', icon: 'compress' },
    decompress: { label: 'RESTORE', tone: 'bg-[#9D8CFF]/15 text-[#C4B5FD]', icon: 'compress' },
    submit: { label: 'SUBMIT', tone: 'bg-[#B392F0]/14 text-[#C4B5FD]', icon: 'agent' }
  };
  const verbOf = (kind: string) => VERB[kind] ?? VERB.agent;
  const rowVerb = (cls: string) => {
    if (cls.startsWith('web')) return VERB.web;
    if (cls === 'mcp-row') return VERB.mcp;
    if (cls === 'fold-row') return VERB.compress;
    if (cls === 'restore-row') return VERB.decompress;
    if (cls === 'background-row') return VERB.bash;
    if (cls === 'submit-row') return VERB.submit;
    return VERB.agent;
  };
  const childVerb = (child: any) => {
    const verb = String(child.verb ?? '').trim().toLowerCase();
    if (verb.startsWith('read')) return VERB.read;
    if (verb.startsWith('grep')) return VERB.grep;
    if (verb.startsWith('find') || verb.startsWith('list') || verb.startsWith('search')) return VERB.find;
    if (verb.startsWith('edit') || verb.startsWith('write')) return VERB.edit;
    if (verb.startsWith('bash') || verb.startsWith('run')) return VERB.bash;
    if (verb.startsWith('web') || verb.startsWith('fetch')) return VERB.web;
    return verbOf(family(child.run?.name ?? '', child.run?.input ?? ''));
  };
  const turnVerb = (item: any) => {
    if (item.counts?.edited) return VERB.edit;
    if (item.counts?.ran) return VERB.bash;
    return VERB.read;
  };
  const groupVerb = (item: any) => (item.counts?.read ? VERB.read : item.counts?.search ? VERB.grep : VERB.read);

  const items: any[] = $derived(
    compactFeed({ runs }, options).filter((item: any) => !omitRun || item.run !== omitRun)
  );

  let expanded = $state<Record<string, boolean>>({});

  function isGroupExpanded(idx: number) {
    return expanded[`group-${idx}`] ?? false;
  }

  function toggleGroup(idx: number) {
    expanded[`group-${idx}`] = !isGroupExpanded(idx);
  }

  function isRowExpanded(key: string, defaultVal = false) {
    return expanded[key] ?? defaultVal;
  }

  function toggleRow(key: string, defaultVal = false) {
    expanded[key] = !isRowExpanded(key, defaultVal);
  }

  function staggerRows(node: HTMLElement) {
    const apply = () => {
      Array.from(node.children).forEach((child, i) => {
        (child as HTMLElement).style.setProperty('--stagger-delay', `${staggerDelay(i, 24, 180)}ms`);
      });
    };
    apply();
    const observer = new MutationObserver(apply);
    observer.observe(node, { childList: true });
    return { destroy: () => observer.disconnect() };
  }

  function childMs(ms: unknown) {
    const n = Number(ms) || 0;
    if (n <= 0) return '';
    return n < 1000 ? `${n}ms` : `${(n / 1000).toFixed(1)}s`;
  }
</script>

<div class="tool-feed font-sans text-[13px] leading-5 text-fg-2" data-testid="tool-feed" data-card="toolstrip" use:staggerRows>
  {#each items as item, idx (idx)}
    {#if item.type === 'turn-line'}
      {@render turnLine(item, idx)}
    {:else if item.type === 'group'}
      {@render exploredGroup(item, idx)}
    {:else if item.type === 'ran'}
      {@render ranRow(item, idx)}
    {:else if item.type === 'edit'}
      {@render editRow(item, idx)}
    {:else if item.type === 'thinking'}
      {@render thinkingRow(item, idx)}
    {:else if item.type === 'web'}
      {@render simpleRow(item, `web-${idx}`, 'web-row')}
    {:else if item.type === 'agent'}
      {@render simpleRow(item, `agent-${idx}`, 'agent-row')}
    {:else if item.type === 'submit'}
      {@render simpleRow(item, `submit-${idx}`, 'submit-row')}
    {:else if item.type === 'background'}
      {@render simpleRow(item, `bg-${idx}`, 'background-row')}
    {:else if item.type === 'execute'}
      {@render executeRow(item, idx)}
    {:else if item.type === 'compress'}
      {@render simpleRow(item, `compress-${idx}`, 'fold-row')}
    {:else if item.type === 'decompress'}
      {@render simpleRow(item, `decompress-${idx}`, 'restore-row')}
    {:else if item.type === 'mcp'}
      {@render simpleRow(item, `mcp-${idx}`, 'mcp-row', 'json')}
    {/if}
  {/each}
</div>

{#snippet micro(kind: string, running: boolean, failed: boolean)}
  {@const Icon = TOOL_ICONS[kind] ?? Terminal}
  <span
    class="flex h-3 w-3 shrink-0 items-center justify-center {failed
      ? 'text-[#FCA5A5]'
      : running
        ? 'text-[#FFB37A]'
        : ''}"
    data-tool-icon={kind}
    aria-hidden="true"
  >
    <Icon size={11} strokeWidth={2.2} />
  </span>
{/snippet}

{#snippet badge(kind: string, label: string, tone: string, running = false, failed = false)}
  <span
    class="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-[0.04em] {failed
      ? 'bg-[#F87171]/15 text-[#FCA5A5]'
      : running
        ? 'bg-[#FF7A3D]/15 text-[#FFB37A]'
        : tone}"
  >
    {@render micro(kind, running, failed)}
    <span>{label}</span>
  </span>
{/snippet}

{#snippet chev(open: boolean)}
  <span
    class="shrink-0 text-[13px] leading-none text-[#69708A] transition-transform duration-100 {open
      ? 'rotate-90 opacity-100'
      : 'opacity-50 group-hover/row:opacity-100'}"
    aria-hidden="true"
  >›</span>
{/snippet}

{#snippet turnLine(item: any, idx: number)}
  {@const open = isRowExpanded(`turn-${idx}`, false)}
  {@const verb = turnVerb(item)}
  <button
    type="button"
    class="turn-line group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px]"
    aria-expanded={open}
    onclick={() => toggleRow(`turn-${idx}`, false)}
  >
    {@render badge(verb.icon, verb.label, verb.tone, false, item.failed)}
    {#if item.failed}<span class="sr-only">failed</span>{/if}
    <span class="min-w-0 flex-1 truncate text-[13px] text-fg-3">{item.label}</span>
    {#if item.totalTime}
      <span class="ml-auto shrink-0 font-mono text-[11px] text-[#69708A] tabular-nums">{item.totalTime}</span>
    {/if}
    {@render chev(open)}
  </button>

  {#if open}
    <div class="my-1 ml-2 space-y-0.5 border-l border-white/[0.1] pl-3">
      {#each compactFeed({ runs }, { ...options, collapsed: false }) as child, cIdx (cIdx)}
        <div class="py-0.5 text-xs text-fg-3">
          {child.title || child.label || child.command || child.path || child.firstSentence || ''}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet exploredGroup(item: any, idx: number)}
  {@const open = isGroupExpanded(idx)}
  {@const verb = groupVerb(item)}
  <div class="explored-group my-0.5">
    <button
      type="button"
      class="group-header group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px] {item.running
        ? 'bg-[#141824]'
        : ''}"
      aria-expanded={open}
      onclick={() => toggleGroup(idx)}
    >
      {@render badge(verb.icon, verb.label, verb.tone, item.running, item.failed)}
      {#if item.running}<span class="sr-only">running</span>{/if}
      <span class="min-w-0 flex-1 truncate text-[13px] text-fg-3">{item.title || item.label}</span>
      <span class="sr-only">{item.label}</span>
      {#if item.duration}
        <span class="ml-auto shrink-0 font-mono text-[11px] {item.running ? 'text-status-working' : 'text-[#69708A]'} tabular-nums">{item.duration}</span>
      {/if}
      {@render chev(open)}
    </button>

    {#if open}
      <div transition:collapse|global class="group-children relative my-1 ml-2 space-y-0.5 border-l border-white/[0.1] pl-3">
        {#each item.children as child, cIdx (cIdx)}
          {@render groupChild(child, idx, cIdx)}
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet groupChild(child: any, idx: number, cIdx: number)}
  {#if child.verb === 'Thinking'}
    {@render thinkingBlock(child, `group-${idx}-think-${cIdx}`, 'py-0.5')}
  {:else}
    {@const key = `group-${idx}-child-${cIdx}`}
    {@const open = isRowExpanded(key, false)}
    {@const verb = childVerb(child)}
    <div class="group-child">
      <button
        type="button"
        class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[28px]"
        aria-expanded={open}
        onclick={() => toggleRow(key, false)}
      >
        {@render badge(verb.icon, verb.label, verb.tone, false, false)}
        {#if child.kind === 'read'}
          <FileIcon path={child.target} />
        {/if}
        <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-[#C6CCE0]">{child.target}</span>
        {@render chev(open)}
      </button>

      {#if open}
        <div transition:collapse|global class="expanded-box my-1 ml-2 min-w-0 max-w-full">
          <ToolBody text={child.run?.output || '(no output)'} path={child.target} />
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet shellCommand(command: any)}{#each highlightShell(command) as tok, t (t)}{#if tok.cls}<span class={tok.cls}>{tok.text}</span>{:else}{tok.text}{/if}{/each}{/snippet}

{#snippet ranRow(item: any, idx: number)}
  {#if item.failed}
    {@render ranFailed(item, idx)}
  {:else}
    {@const key = `ran-${idx}`}
    {@const open = isRowExpanded(key, false)}
    <div class="{item.running ? 'running-row' : 'ran-row'} my-0.5">
      <button
        type="button"
        class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px] {item.running
          ? 'bg-[#141824]'
          : ''}"
        aria-expanded={open}
        onclick={() => toggleRow(key, false)}
      >
        {@render badge('bash', 'BASH', 'bg-[#3ECF8E]/12 text-[#5CE0A4]', item.running, false)}
        {#if item.running}<span class="sr-only">running</span>{/if}
        <span class="min-w-0 truncate text-[12px] {item.target ? 'shrink-0 text-[#C6CCE0]' : 'flex-1 font-mono text-[#C6CCE0]'}">
          {item.title || item.command}
        </span>
        {#if item.target}
          <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4">{item.target}</span>
        {/if}
        {@render rowTail(item, open, false)}
      </button>
      {#if open}
        {@render ranExpanded(item)}
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet ranExpanded(item: any)}
  <div transition:collapse|global class="expanded-box my-1 ml-2 min-w-0 max-w-full">
    <ToolBody text={item.run?.output || '(no output)'} />
  </div>
{/snippet}

{#snippet rowTail(item: any, open: boolean, withFailed: boolean)}
  {#if item.hint}
    <span class="shrink-0 font-mono text-[11px] text-[#69708A] tabular-nums">{item.hint}</span>
  {/if}
  {#if item.duration}
    <span class="ml-auto shrink-0 font-mono text-[11px] {item.running ? 'text-status-working' : withFailed && item.failed ? 'text-status-failed' : 'text-[#69708A]'} tabular-nums">{item.duration}</span>
  {/if}
  {@render chev(open)}
{/snippet}

{#snippet ranFailed(item: any, idx: number)}
  {@const key = `ran-${idx}`}
  {@const open = isRowExpanded(key, true)}
  <div class="failed-card my-1 min-w-0 max-w-full rounded-xl border border-[#F87171]/20 bg-[var(--tool-failed-tint)] p-2" data-testid="failed-row">
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-1 py-0.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:outline-none sm:min-h-[28px]"
      aria-expanded={open}
      onclick={() => toggleRow(key, true)}
    >
      {@render badge('bash', 'BASH', 'bg-[#3ECF8E]/12 text-[#5CE0A4]', false, true)}
      <span class="sr-only">failed, exit {item.exitCode || 1}</span>
      <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-[#F3F4F8]">{item.title || item.command}</span>
      <span class="shrink-0 font-mono text-[11px] font-medium text-status-failed tabular-nums">
        {item.exitCode !== null ? `exit ${item.exitCode}` : 'failed'}{item.duration ? ` · ${item.duration}` : ''}
      </span>
      {@render chev(open)}
    </button>

    {#if item.errorTail}
      {@render errorTailBox(item.errorTail)}
    {/if}

    {#if open}
      <div transition:collapse|global class="expanded-box mt-2 min-w-0 max-w-full">
        <ToolBody text={item.run?.output || '(no output)'} />
      </div>
    {/if}
  </div>
{/snippet}

{#snippet editRow(item: any, idx: number)}
  {@const key = `edit-${idx}`}
  {@const open = isRowExpanded(key, item.failed)}
  <div class="edit-row my-0.5 {item.failed ? 'rounded-xl bg-[var(--tool-failed-tint)] p-1.5' : ''}">
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px] {item.running
        ? 'bg-[#141824]'
        : ''}"
      aria-expanded={open}
      onclick={() => toggleRow(key, item.failed)}
    >
      {@render badge('edit', 'EDIT', 'bg-[#FBBF24]/15 text-[#FCD34D]', item.running, item.failed)}
      <FileIcon path={item.path} />
      <span class="min-w-0 truncate text-[12px] {item.target ? 'shrink-0 text-[#F3F4F8]' : 'flex-1 font-mono text-[#F3F4F8]'}">
        {item.title || item.path}
      </span>
      {#if item.target}
        <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4">{item.target}</span>
      {/if}
      {#if item.additions > 0}
        <span class="shrink-0 rounded bg-[#3ECF8E]/15 px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-[#5CE0A4] tabular-nums">+{item.additions}</span>
      {/if}
      {#if item.deletions > 0}
        <span class="shrink-0 rounded bg-[#F87171]/15 px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-[#FCA5A5] tabular-nums">−{item.deletions}</span>
      {/if}
      {#if item.duration}
        <span class="ml-auto shrink-0 font-mono text-[11px] {item.running ? 'text-status-working' : 'text-[#69708A]'} tabular-nums">{item.duration}</span>
      {/if}
      {@render chev(open)}
    </button>

    {#if open}
      <div transition:collapse|global class="expanded-box my-1 ml-2 min-w-0 max-w-full">
        <ToolBody text={item.run?.display?.diff || item.run?.output || '(no diff)'} path={item.path} language="diff" />
      </div>
    {/if}
  </div>
{/snippet}

{#snippet thinkingRow(item: any, idx: number)}
  {#if item.empty}
    <div class="thinking-pulse my-0.5 flex min-h-[44px] items-center gap-2.5 px-2 py-1.5 text-[13px] text-fg-4 sm:min-h-[32px]" data-testid="thinking-pulse">
      {@render badge('thinking', 'THINK', 'bg-[#B392F0]/14 text-[#C4B5FD]', true, false)}
      <span>Thinking…</span>
      {#if item.duration}
        <span class="ml-auto shrink-0 font-mono text-[11px] text-status-working tabular-nums">{item.duration}</span>
      {/if}
    </div>
  {:else}
    {@render thinkingBlock(item, `think-${idx}`, 'my-0.5')}
  {/if}
{/snippet}

{#snippet thinkingBlock(item: any, key: string, cls: string)}
  {@const text = String(item.text ?? '').trim()}
  {@const lines = item.lineCount || (text ? text.split('\n').length : 0)}
  {@const header = item.firstSentence || text.split('\n')[0] || 'Thinking'}
  {@const open = isRowExpanded(key, Boolean(item.live) && liveThinking)}
  <div class="thinking-block {cls}">
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px]"
      aria-expanded={open}
      onclick={() => toggleRow(key, Boolean(item.live) && liveThinking)}
    >
      {@render badge('thinking', 'THINK', 'bg-[#B392F0]/14 text-[#C4B5FD]', Boolean(item.live), false)}
      <span class="min-w-0 flex-1 truncate text-[13px] text-[#C6CCE0]">{header}</span>
      <span class="ml-auto shrink-0 font-mono text-[11px] text-[#69708A] tabular-nums">
        {#if item.duration}{item.duration} · {/if}{lines} {lines === 1 ? 'line' : 'lines'}
      </span>
      {@render chev(open)}
    </button>

    {#if open && text}
      <div
        transition:collapse|global
        class="my-1 ml-2 border-l border-white/[0.1] pr-1 pl-3 text-[13px] leading-5 text-[#C6CCE0] whitespace-pre-wrap [overflow-wrap:anywhere] select-text"
      >{text}</div>
    {/if}
  </div>
{/snippet}

{#snippet simpleRow(item: any, key: string, cls: string, language: string = '')}
  {@const open = isRowExpanded(key, item.failed)}
  {@const verb = rowVerb(cls)}
  <div class="{cls} my-0.5 {item.failed ? 'rounded-xl bg-[var(--tool-failed-tint)] p-1.5' : ''}">
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px] {item.running
        ? 'bg-[#141824]'
        : ''}"
      aria-expanded={open}
      onclick={() => toggleRow(key, item.failed)}
    >
      {@render badge(verb.icon, verb.label, verb.tone, item.running, item.failed)}
      <span class="min-w-0 truncate text-[12px] {item.target ? 'shrink-0 text-[#C6CCE0]' : 'flex-1 text-[#C6CCE0]'}">
        {item.title}
      </span>
      {#if item.target}
        <span class="min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4">{item.target}</span>
      {/if}
      {#if item.duration}
        <span class="ml-auto shrink-0 font-mono text-[11px] {item.running ? 'text-status-working' : 'text-[#69708A]'} tabular-nums">{item.duration}</span>
      {/if}
      {@render chev(open)}
    </button>

    {#if open}
      <div transition:collapse|global class="expanded-box my-1 ml-2 min-w-0 max-w-full">
        <ToolBody text={item.run?.output || '(no output)'} {language} />
      </div>
    {/if}
  </div>
{/snippet}

{#snippet executeRow(item: any, idx: number)}
  {@const key = `exec-${idx}`}
  {@const open = isRowExpanded(key, item.failed)}
  {@const add = item.mutationStats?.reduce((n: number, s: any) => n + s.additions, 0) ?? 0}
  {@const del = item.mutationStats?.reduce((n: number, s: any) => n + s.deletions, 0) ?? 0}
  <div
    class="execute-row my-0.5 {item.failed
      ? 'failed-card rounded-xl border border-[#F87171]/20 bg-[var(--tool-failed-tint)] p-2'
      : ''}"
    data-testid="toolfeed-execute-row"
  >
    <button
      type="button"
      class="group/row flex min-h-[44px] w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors select-none hover:bg-[#181D2B] focus-visible:ring-1 focus-visible:ring-border focus-visible:outline-none sm:min-h-[32px] {item.running
        ? 'bg-[#141824]'
        : ''}"
      aria-expanded={open}
      onclick={() => toggleRow(key, item.failed)}
    >
      {@render badge('execute', 'EXEC', 'bg-[#1B2030] text-[#C6CCE0]', item.running, item.failed)}
      {#if item.running}<span class="sr-only">running</span>{/if}
      <span class="min-w-0 text-[12px] text-fg-2 [overflow-wrap:anywhere] whitespace-pre-line {item.target ? 'flex-1 sm:max-w-[60%] sm:flex-none sm:shrink-0' : 'flex-1'}">
        {item.note || item.title || item.summary || item.command}
      </span>
      {#if item.target}
        <span class="hidden min-w-0 flex-1 truncate font-mono text-[12px] text-fg-4 sm:block">{item.target}</span>
      {/if}
      {#if add > 0}
        <span class="shrink-0 rounded bg-[#3ECF8E]/15 px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-[#5CE0A4] tabular-nums">+{add}</span>
      {/if}
      {#if del > 0}
        <span class="shrink-0 rounded bg-[#F87171]/15 px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-[#FCA5A5] tabular-nums">−{del}</span>
      {/if}
      {@render rowTail(item, open, true)}
    </button>

    {#if item.failed && item.errorTail}
      {@render errorTailBox(item.errorTail)}
    {/if}

    {#if open}
      {@render executeExpanded(item)}
    {/if}
  </div>
{/snippet}

{#snippet errorTailBox(tail: string)}
  {@const lines = tail.split('\n')}
  <div class="error-tail mt-1.5 ml-2 min-w-0 border-l-2 border-status-failed pl-2 font-mono text-[12px] text-fg-3 [overflow-wrap:anywhere] select-text">
    {#each lines as line, i}
      <div class="whitespace-pre-wrap {i === lines.length - 1 ? 'text-failed-fg' : ''}">{line}</div>
    {/each}
  </div>
{/snippet}

{#snippet executeExpanded(item: any)}
  <div transition:collapse|global class="expanded-box my-1 ml-2 min-w-0 max-w-full overflow-x-auto [overflow-wrap:anywhere] rounded-xl border border-white/[0.09] bg-[#0B0D14] p-2.5">
    {#if item.children && item.children.length > 0}
      <div class="mb-2.5 space-y-1">
        <div class="font-mono text-[10px] font-semibold tracking-[0.04em] text-fg-3 uppercase">Calls</div>
        {#each item.children as child, cIdx (child.toolId || child.key || cIdx)}
          {@render execChild(child)}
        {/each}
      </div>
    {/if}

    {#if item.code}
      <div class="mt-2">
        <div class="mb-1 font-mono text-[10px] font-semibold tracking-[0.04em] text-fg-3 uppercase">Code</div>
        <ToolBody text={item.code} language="code" />
      </div>
    {:else if item.run?.input}
      <pre class="mb-2 font-mono text-[12px] whitespace-pre-wrap text-fg-3">{item.run.input}</pre>
    {/if}

    {#if item.run?.output}
      <div class="mt-2 border-t border-white/[0.07] pt-2">
        <div class="mb-1 font-mono text-[10px] font-semibold tracking-[0.04em] text-fg-3 uppercase">Output</div>
        <ToolBody text={item.run.output} />
      </div>
    {/if}
  </div>
{/snippet}

{#snippet execChild(child: any)}
  {@const verb = verbOf(family(child.name, child.input))}
  <div class="child-row border-l border-white/[0.1] py-0.5 pl-2 text-xs">
    <div class="flex items-center gap-2 font-mono text-[#C6CCE0]">
      {@render badge(verb.icon, verb.label, verb.tone, child.status === 'running', child.status === 'failed')}
      <span class="min-w-0 flex-1 truncate text-fg-4">{child.target || child.input}</span>
      {#if child.overlap}
        <span class="rounded bg-[#1B2030] px-1 py-0.5 text-[10px] text-[#C6CCE0]">parallel</span>
      {/if}
      {#if child.status === 'running'}
        <span class="font-mono text-[11px] text-status-working">running…</span>
      {:else if child.status === 'failed'}
        <span class="font-mono text-[11px] text-status-failed">failed</span>
      {:else if childMs(child.elapsedMs)}
        <span class="shrink-0 font-mono text-[11px] text-[#69708A] tabular-nums">{childMs(child.elapsedMs)}</span>
      {/if}
    </div>
    {#if child.display?.diff}
      <div class="mt-1 rounded-lg bg-[#0B0D14] p-1.5 font-mono text-[11px] whitespace-pre-wrap">
        <ToolBody text={child.display.diff} embedded />
      </div>
    {:else if child.output}
      <div class="mt-1 max-h-40 overflow-auto rounded-lg bg-[#0B0D14] p-1.5 font-mono text-[11px] text-fg-3 whitespace-pre-wrap">
        <ToolBody text={child.output} embedded />
      </div>
    {/if}
  </div>
{/snippet}

<style>
  .tool-feed {
    position: relative;
    padding: 2px 0;
  }

  .tool-feed > * {
    animation: trace-row 180ms var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)) both;
    animation-delay: var(--stagger-delay, 0ms);
  }

  @keyframes trace-row {
    from {
      opacity: 0;
      transform: translateY(4px);
      filter: blur(1px);
    }
    to {
      opacity: 1;
      transform: none;
      filter: none;
    }
  }

  .tool-feed :global(.md-file-icon) {
    margin-right: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .tool-feed > * {
      animation: none;
    }
    .group-children, .expanded-box {
      transition: none !important;
    }
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border-width: 0;
  }
</style>
