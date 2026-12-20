<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    items: z.array(
      z.object({
        label: z.string(),
        value: z.union([z.string(), z.number()]),
        delta: z.string().optional()
      })
    )
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';

  let { props }: ComponentRenderProps<typeof schema> = $props();

  const items = $derived(Array.isArray(props.items) ? props.items : []);

  function deltaTone(delta: string) {
    const trimmed = delta.trim();
    if (trimmed.startsWith('+')) return 'border-status-done/30 bg-status-done/10 text-status-done';
    if (trimmed.startsWith('-')) return 'border-brand/30 bg-brand/10 text-[#EEA78C]';
    return 'border-border-strong/70 bg-surface-2 text-fg-3';
  }
</script>

<div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2 md:grid-cols-3">
  {#each items as item, index (index)}
    <div class="min-w-0 rounded-xl border border-border/80 bg-surface-1/90 px-3.5 py-2.5 shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]">
      <div class="truncate font-mono text-[10px] tracking-[0.08em] text-fg-4 uppercase">{item?.label ?? ''}</div>
      <div class="mt-1 flex min-w-0 items-baseline gap-2">
        <span class="truncate font-display text-[20px] leading-tight font-bold text-fg-1 tabular-nums">{item?.value ?? ''}</span>
        {#if item?.delta}
          <span class="shrink-0 rounded-full border px-1.5 py-0.5 font-mono text-[10.5px] leading-none {deltaTone(item.delta)}">
            {item.delta}
          </span>
        {/if}
      </div>
    </div>
  {/each}
</div>
