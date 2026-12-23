<script lang="ts">
  import { activateBoundSession, appsStore, sessionRuntime } from '$lib/plugins/blockRuntime';
  import BlockFeed from './BlockFeed.svelte';
  import BlockComposer from './BlockComposer.svelte';

  interface Props {
    projectId: string;
    pluginId: string;
    sessionId?: string | null;
    placeholder?: string;
    composerLabel?: string;
    showHeader?: boolean;
    label?: string;
    compact?: boolean;
    onselect?: (id: string) => void;
    onNavigate?: (path: string) => void | Promise<void>;
  }

  let {
    projectId,
    pluginId,
    sessionId = null,
    placeholder = 'No messages yet.',
    composerLabel = 'Send',
    showHeader = true,
    label = 'Session',
    compact = false,
    onselect,
    onNavigate
  }: Props = $props();

  $effect(() => {
    activateBoundSession(sessionId);
  });

  const activeId = $derived(sessionId ?? sessionRuntime.selected ?? null);
  const sessions = $derived(appsStore.sessions[projectId] ?? []);
  const current = $derived(
    activeId
      ? sessions.find((item) => item.id === activeId) ??
          (sessionRuntime.selectedSession?.id === activeId ? sessionRuntime.selectedSession : null)
      : null
  );
  const status = $derived(activeId ? appsStore.statuses[activeId] ?? sessionRuntime.statuses[activeId] ?? 'idle' : 'idle');
</script>

<section class="wick-block-view" part="session-view">
  {#if showHeader}
    <header class="wick-block-view-head">
      <span class="wick-block-dot" data-status={status}></span>
      <span class="wick-block-view-title">{current?.title || (activeId ? activeId : 'No session selected')}</span>
      <span class="wick-block-view-status">{status}</span>
    </header>
  {/if}
  <div class="wick-block-view-body">
    <BlockFeed
      {projectId}
      {pluginId}
      sessionId={activeId}
      {placeholder}
      {showHeader}
      {label}
      {compact}
      {onselect}
      {onNavigate}
    />
    <BlockComposer
      {projectId}
      {pluginId}
      sessionId={activeId}
      label={composerLabel}
      {showHeader}
      {compact}
      {onselect}
      {onNavigate}
    />
  </div>
</section>
