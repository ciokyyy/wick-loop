<script lang="ts">
  import type { Snippet } from 'svelte';
  import {
    Select as SelectPrimitive,
    SelectTrigger,
    SelectContent,
    SelectItem,
    SelectItemIndicator,
    SelectSeparator
  } from '@ui-sdk/svelte/select';
  import CheckIcon from '@lucide/svelte/icons/check';
  import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
  import { cn } from '$lib/utils';
  import { pushOverlay } from '$lib/overlayStack.svelte';

  type Option = { value: string; label: string; divider?: boolean };
  let { value = '', options, label, placeholder = '', disabled = false, class: className, contentClass, onchange, trigger, item }: {
    value?: string;
    options: Option[];
    label: string;
    placeholder?: string;
    disabled?: boolean;
    class?: string;
    contentClass?: string;
    onchange?: (value: string) => void;
    trigger?: Snippet<[string]>;
    item?: Snippet<[Option]>;
  } = $props();

  let open = $state(false);
  $effect(() => {
    if (!open) return;
    return pushOverlay(() => {
      open = false;
    }, { nested: true });
  });
  const shown = $derived(options.find((option) => option.value === value)?.label ?? placeholder);
  const items = $derived(options.map(({ value: optionValue, label: optionLabel }) => ({ value: optionValue, label: optionLabel })));
</script>

<SelectPrimitive
  {items}
  value={value === '' ? null : value}
  bind:open
  {disabled}
  {placeholder}
  onValueChange={(next) => { if (next != null) onchange?.(next); }}
>
  <SelectTrigger aria-label={label} class={cn('field ui-press flex items-center justify-between gap-2 text-left cursor-pointer disabled:cursor-not-allowed disabled:opacity-50 hover:border-border-strong focus-visible:border-brand focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-[var(--focus-ring)]', className)}>
    {#if trigger}
      {@render trigger(shown)}
    {:else}
      <span class="truncate">{shown}</span>
      <ChevronDownIcon class={cn('size-4 shrink-0 text-fg-3 transition-transform', open && 'rotate-180')} />
    {/if}
  </SelectTrigger>
  <SelectContent
    sideOffset={6}
    class={cn('ui-popup z-[70] max-h-[min(45dvh,var(--available-height))] min-w-(--anchor-width) overflow-y-auto rounded-xl border border-border-strong bg-surface-2 p-1 shadow-popover outline-hidden [transform-origin:var(--transform-origin)]', contentClass)}
  >
    {#each options as option (option.value)}
      {#if option.divider}<SelectSeparator class="my-1 h-px bg-border" />{/if}
      <SelectItem value={option.value} label={option.label}
        class="relative flex w-full cursor-pointer select-none items-center rounded-lg py-2 pr-8 pl-2 text-[13px] text-fg-2 outline-none transition-colors data-highlighted:bg-surface-3 data-highlighted:text-fg-1 data-disabled:cursor-not-allowed data-disabled:opacity-50">
        {#if item}{@render item(option)}{:else}{option.label}{/if}
        <SelectItemIndicator class="absolute right-2 flex size-4 items-center justify-center text-brand">
          <CheckIcon class="size-4" />
        </SelectItemIndicator>
      </SelectItem>
    {/each}
  </SelectContent>
</SelectPrimitive>
