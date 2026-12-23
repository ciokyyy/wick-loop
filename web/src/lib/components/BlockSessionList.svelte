<script lang="ts">
  import { onMount } from 'svelte';
  import { appSessionPath } from '$lib/apps/paths';
  import { appsStore, loadAppSessions, sessionRuntime } from '$lib/plugins/blockRuntime';

  interface Props {
    projectId: string;
    pluginId: string;
    sessionId?: string | null;
    compact?: boolean;
    placeholder?: string;
    showHeader?: boolean;
    label?: string;
    onselect?: (id: string) => void;
    onNavigate?: (path: string) => void | Promise<void>;
  }

  let {
    projectId,
    pluginId,
    sessionId = null,
    compact = false,
    placeholder = 'No sessions yet.',
    showHeader = true,
    label = 'Sessions',
    onselect,
    onNavigate
  }: Props = $props();

  const sessions = $derived(appsStore.sessions[projectId] ?? []);
  const activeId = $derived(sessionId ?? sessionRuntime.selected ?? null);

  onMount(() => {
    void loadAppSessions(projectId).catch((cause) => sessionRuntime.fail(cause));
  });

  function pick(id: string) {
    if (onselect) onselect(id);
    else void onNavigate?.(appSessionPath(pluginId, id));
  }
</script>

<div class="wick-block-list" part="session-list" data-compact={compact ? 'true' : undefined}>
  {#if showHeader}<div class="wick-block-list-title">{label}</div>{/if}
  {#if sessions.length === 0}
    <div class="wick-block-list-empty">{placeholder}</div>
  {:else}
    {#each sessions as item (item.id)}
      <button
        type="button"
        class={item.id === activeId ? 'wick-block-row is-selected' : 'wick-block-row'}
        part="session-row"
        aria-current={item.id === activeId ? 'true' : undefined}
        onclick={() => pick(item.id)}
      >
        <span class="wick-block-dot" data-status={appsStore.statuses[item.id] ?? sessionRuntime.statuses[item.id] ?? 'idle'}></span>
        <span class="wick-block-row-title">{item.title || 'Untitled'}</span>
      </button>
    {/each}
  {/if}
</div>
