<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    title: z.string(),
    items: z.array(
      z.object({
        label: z.string(),
        value: z.number(),
        percent: z.number().optional()
      })
    )
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';

  let { props }: ComponentRenderProps<typeof schema> = $props();

  const FILLS = [
    'linear-gradient(90deg, #EB5324, #EF6A40)',
    'linear-gradient(90deg, #60A5FA, #93C5FD)',
    'linear-gradient(90deg, #3ECF8E, #6EE7B7)',
    'linear-gradient(90deg, #F5A524, #FBBF24)'
  ];

  const items = $derived(Array.isArray(props.items) ? props.items : []);
  const max = $derived(Math.max(1, ...items.map((item) => (Number.isFinite(Number(item?.value)) ? Number(item.value) : 0))));

  function widthPercent(item: { value?: number; percent?: number }) {
    const raw =
      typeof item?.percent === 'number' && Number.isFinite(item.percent)
        ? item.percent
        : ((Number.isFinite(Number(item?.value)) ? Number(item.value) : 0) / max) * 100;
    return Math.max(0, Math.min(100, Number.isFinite(raw) ? raw : 0));
  }

  function valueLabel(item: { value?: number; percent?: number }) {
    const value = item?.value ?? 0;
    return typeof item?.percent === 'number' && Number.isFinite(item.percent) ? `${value} · ${item.percent}%` : String(value);
  }
</script>

<div class="min-w-0 rounded-xl border border-border/80 bg-surface-1/90 px-3.5 py-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]">
  {#if props.title}
    <h3 class="font-display text-[13px] leading-snug font-semibold text-fg-1">{props.title}</h3>
  {/if}
  <div class="mt-2.5 space-y-2.5">
    {#each items as item, index (index)}
      <div class="min-w-0">
        <div class="mb-1 flex min-w-0 items-baseline justify-between gap-2">
          <span class="min-w-0 truncate font-mono text-[11px] text-fg-2">{item?.label ?? ''}</span>
          <span class="shrink-0 font-mono text-[11px] text-fg-3 tabular-nums">{valueLabel(item)}</span>
        </div>
        <div class="h-2 overflow-hidden rounded-full bg-[#1C2132]">
          <div
        class="h-full rounded-full transition-[width] duration-[var(--dur-base)] ease-out motion-reduce:transition-none"
            style="width: {widthPercent(item)}%; background: {FILLS[index % FILLS.length]};"
          ></div>
        </div>
      </div>
    {/each}
  </div>
</div>
