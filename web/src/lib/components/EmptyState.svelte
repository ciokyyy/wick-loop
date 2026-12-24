<script lang="ts">
  import type { Component } from 'svelte';

  let {
    icon,
    title,
    description = '',
    actionLabel = '',
    onaction = undefined
  }: {
    icon?: Component<{ class?: string }>;
    title: string;
    description?: string;
    actionLabel?: string;
    onaction?: () => void;
  } = $props();
  let Icon = $derived(icon);
</script>

<div
  data-empty-state
  class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-surface-card/60 px-4 py-8 text-center"
>
  {#if Icon}
    <Icon class="size-5 text-fg-4" />
  {/if}
  <p class="text-[13px] font-medium text-fg-2">{title}</p>
  {#if description}
    <p class="text-[11.5px] text-fg-4">{description}</p>
  {/if}
  {#if actionLabel && onaction}
    <button type="button" class="btn btn-outline ui-press mt-1" onclick={onaction}>{actionLabel}</button>
  {/if}
</div>
