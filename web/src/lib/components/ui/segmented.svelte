<script lang="ts">
  import { SegmentedControl, SegmentedControlIndicator, SegmentedControlItem } from '@ui-sdk/svelte/segmented-control';
  import { cn } from '$lib/utils';

  type Item = {
    value: string;
    label: string;
    href?: string;
    dot?: boolean;
  };

  let {
    items,
    value,
    onValueChange,
    label,
    class: className = '',
    itemClass = '',
    indicatorClass = '',
    disabled = false
  }: {
    items: Item[];
    value: string;
    onValueChange?: (value: string) => void;
    label: string;
    class?: string;
    itemClass?: string;
    indicatorClass?: string;
    disabled?: boolean;
  } = $props();

  const container = 'flex w-fit max-w-full items-center gap-0.5 rounded-xl border border-border/70 bg-surface-1/80 p-0.5 shadow-card';
  const indicator = 'rounded-lg border border-border-strong/70 bg-surface-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)] transition-[left,width,top,height] duration-[var(--dur-base)] ease-[var(--ease-in-out-quint)]';
  const itemBase = 'flex h-7 max-sm:min-h-11 shrink-0 items-center justify-center whitespace-nowrap rounded-lg px-2.5 text-[12px] font-medium transition-colors data-[checked]:text-fg-1 data-[unchecked]:text-fg-3 data-[unchecked]:hover:text-fg-1';
  const linkBase = 'inline-flex min-h-11 max-w-[180px] items-center gap-1.5 rounded-[10px] px-2.5 py-1.5 text-[12px] font-medium transition-colors duration-[var(--dur-base)] ease-[var(--ease-out-expo)] sm:min-h-9 sm:max-w-none';
</script>

{#if items.some((item) => item.href !== undefined)}
  <div role="group" aria-label={label} class={cn(container, className)}>
    {#each items as item (item.value)}
      {@const active = value === item.value}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class={cn(
          linkBase,
          active
            ? 'border border-border-strong/70 bg-surface-3 text-fg-1'
            : 'border border-transparent text-fg-3 hover:text-fg-1',
          itemClass
        )}
      >
        {#if item.dot}
          <span class={cn('size-1.5 shrink-0 rounded-full', active ? 'bg-brand' : 'bg-fg-4')} aria-hidden="true"></span>
        {/if}
        <span class="truncate">{item.label}</span>
      </a>
    {/each}
  </div>
{:else}
  <SegmentedControl
    aria-label={label}
    {value}
    {disabled}
    onValueChange={(next) => {
      if (next) onValueChange?.(next);
    }}
    class={cn(container, className)}
  >
    <SegmentedControlIndicator class={cn(indicator, indicatorClass)} />
    {#each items as item (item.value)}
      <SegmentedControlItem
        value={item.value}
        onclick={() => {
          if (item.value === value) onValueChange?.(item.value);
        }}
        class={cn(itemBase, itemClass)}
      >
        {item.label}
      </SegmentedControlItem>
    {/each}
  </SegmentedControl>
{/if}
