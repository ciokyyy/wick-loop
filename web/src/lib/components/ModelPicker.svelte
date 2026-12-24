<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Search from '@lucide/svelte/icons/search';
  import EmptyState from './EmptyState.svelte';
  import {
    Command,
    CommandEmpty,
    CommandGroup,
    CommandGroupLabel,
    CommandInput,
    CommandItem,
    CommandList
  } from '@ui-sdk/svelte/command';
  import { Popover, PopoverContent, PopoverTrigger } from '@ui-sdk/svelte/popover';
  import { modelIconId } from '$lib/brands';
  import { modelGroups, windowLabel } from '$lib/models';
  import type { Model, ModelCost } from '$lib/api/types';
  import Brand from './Brand.svelte';

  let { models = [], value = $bindable(''), label = 'Model', disabled = false,
    searchable = true, efforts = [], effort = '', oneffort, onchange }: {
    models?: Model[]; value?: string; label?: string; disabled?: boolean;
    searchable?: boolean; efforts?: string[]; effort?: string;
    oneffort?: (value: string) => void; onchange?: (id: string) => void;
  } = $props();
  let search = $state('');
  let open = $state(false);
  let highlight = $state<string | null>(null);
  const selected = $derived(models.find((model) => model.id === value));
  const groups = $derived(modelGroups(models, search));

  const priceLabel = (cost: ModelCost | null | undefined) =>
    cost ? `$${cost.inputPerM}/$${cost.outputPerM} per M` : '';

  function choose(id: string) {
    if (id === value) {
      open = false;
      search = '';
      return;
    }
    value = id;
    search = '';
    open = false;
    onchange?.(id);
  }
</script>

<div class="flex flex-col gap-1.5 text-[12px] text-fg-3">
  <span>{label}</span>
  <Popover bind:open onOpenChange={(next) => { if (!next) { search = ''; highlight = null; } }}>
    <PopoverTrigger
      class="ui-press flex h-9 max-sm:min-h-11 w-full items-center justify-between gap-2 rounded-xl border border-white/[0.08] bg-surface-input px-2.5 text-left transition-colors hover:border-white/[0.14] hover:bg-surface-raised"
      aria-label={`Show ${label.toLowerCase()} options`}
      {disabled}
    >
      <span class="flex min-w-0 flex-1 items-center gap-2">
        {#if selected}
          <Brand id={modelIconId(selected)} size={16} />
          <span class="min-w-0 flex-1 truncate text-[13px] text-fg-1">{selected.label}</span>
          <span class="shrink-0 font-mono text-[11px] tabular-nums text-fg-4">{windowLabel(selected)}</span>
        {:else}
          <span class="min-w-0 flex-1 truncate text-[13px] text-fg-3">{value || 'Select a model…'}</span>
        {/if}
        <ChevronDown class="size-4 shrink-0 text-fg-3" />
      </span>
    </PopoverTrigger>
    <PopoverContent
      side="top"
      align="start"
      sideOffset={6}
      collisionPadding={8}
      class="ui-popup w-[min(370px,calc(100vw-2rem))] max-w-[calc(100vw-2rem)] overflow-hidden rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-0 text-fg-1 shadow-[inset_0_1px_0_rgba(255,255,255,0.08),0_30px_70px_-14px_rgba(0,0,0,0.95)] backdrop-blur-2xl"
    >
      <Command
        bind:value={highlight}
        bind:query={search}
        autoHighlight
        onAction={(id) => choose(id)}
      >
        {#if searchable}
          <CommandInput
            aria-label={label}
            placeholder="Search models…"
            class="h-11 w-full border-0 border-b border-white/[0.07] bg-transparent px-3 text-[13px] text-fg-1 outline-none placeholder:text-fg-4"
          />
        {/if}
        <CommandEmpty>
<EmptyState icon={Search} title="No matching models." description="Try another search." />
        </CommandEmpty>
        <CommandList data-testid="model-viewport" class="max-h-[min(45dvh,360px)] overflow-y-auto p-1.5">
          {#each groups as [heading, items] (heading)}
            <CommandGroup>
              <CommandGroupLabel class="px-2 pb-1 pt-1.5 font-mono text-[10px] font-semibold tracking-[0.08em] text-fg-4 uppercase">{heading}</CommandGroupLabel>
              {#each items as model (model.id)}
                <CommandItem
                  value={model.id}
                  label={model.label}
                  keywords={[model.id, model.provider, windowLabel(model)]}
                  class="flex max-sm:min-h-11 cursor-pointer items-center gap-2 rounded-xl border border-transparent px-2 py-2 text-[13px] text-fg-1 outline-none data-highlighted:border-brand/30 data-highlighted:bg-surface-badge {value === model.id ? 'border-brand/30 bg-surface-badge' : ''}"
                >
                  <Brand id={modelIconId(model)} size={16} />
                  <span class="min-w-0 flex-1">
                    <span class="block truncate">{model.label} · {windowLabel(model)}{model.stale ? ' · stale' : ''}</span>
                    {#if priceLabel(model.cost)}<span class="block font-mono text-[10px] text-fg-4">{priceLabel(model.cost)}</span>{/if}
                  </span>
                  {#if value === model.id}<Check class="size-3.5 shrink-0 text-accent-local-fg" />{/if}
                </CommandItem>
              {/each}
            </CommandGroup>
          {/each}
        </CommandList>
      </Command>
      {#if efforts.length > 0}
        <div class="flex items-center justify-between gap-2 border-t border-white/[0.08] bg-surface-footer px-3 py-2.5">
          <span class="font-mono text-[10.5px] uppercase tracking-[0.06em] text-fg-soft">Reasoning</span>
          <div class="inline-flex rounded-lg bg-surface-2 p-0.5 font-mono text-[10.5px]" role="group" aria-label="Reasoning effort">
            {#each efforts as option (option)}
              <button
                type="button"
                aria-pressed={effort === option}
                class="rounded-md px-2 py-0.5 transition-colors {effort === option ? 'bg-brand/20 font-semibold text-accent-local-fg' : 'text-fg-soft hover:text-fg-1'}"
                onclick={() => oneffort?.(option)}
              >{option}</button>
            {/each}
          </div>
        </div>
      {/if}
    </PopoverContent>
  </Popover>
</div>
