<script lang="ts">
  import type { FeedItem } from '$lib/feed';
  import { activateBoundSession, sessionRuntime } from '$lib/plugins/blockRuntime';

  interface Props {
    projectId: string;
    pluginId: string;
    sessionId?: string | null;
    placeholder?: string;
    showHeader?: boolean;
    label?: string;
    compact?: boolean;
    onselect?: (id: string) => void;
    onNavigate?: (path: string) => void | Promise<void>;
  }

  let { projectId: _projectId, pluginId: _pluginId, sessionId = null, placeholder = 'No messages yet.' }: Props = $props();

  $effect(() => {
    activateBoundSession(sessionId);
  });

  const feed = $derived(sessionRuntime.feed);

  function labelOf(item: FeedItem): string {
    if (item.kind === 'user' || item.kind === 'assistant') return '';
    if (item.kind === 'tool') return item.name ?? item.tool ?? 'tool';
    return item.kind;
  }

  function textOf(item: FeedItem): string {
    const text = item.text ?? item.summary ?? item.output ?? item.detail ?? '';
    if (item.kind !== 'tool') return text;
    const tool = item.name ?? item.tool ?? 'tool';
    return text ? `${tool} · ${text}` : tool;
  }

  const rows = $derived(
    feed.items
      .map((item) => ({ id: item.id, kind: item.kind, label: labelOf(item), text: textOf(item) }))
      .filter((row) => row.text.trim().length > 0)
  );
</script>

<div class="wick-block-feed" part="feed" role="log" aria-label="Session feed">
  {#if rows.length === 0}
    <div class="wick-block-feed-empty">{placeholder}</div>
  {:else}
    {#if sessionRuntime.hasMore}
      <button type="button" class="wick-block-feed-more" onclick={() => sessionRuntime.loadEarlier()}>Load earlier</button>
    {/if}
    {#each rows as row (row.id)}
      <article class="wick-block-msg" data-kind={row.kind}>
        {#if row.label}<div class="wick-block-msg-label">{row.label}</div>{/if}
        <p class="wick-block-msg-text">{row.text}</p>
      </article>
    {/each}
  {/if}
</div>
