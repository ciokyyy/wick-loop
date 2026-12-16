<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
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
  import type { Model } from '$lib/api/types';
  import Brand from './Brand.svelte';

  let { models = [], value = $bindable(''), label = 'Model', disabled = false,
    searchable = true, onchange }: {
    models?: Model[]; value?: string; label?: string; disabled?: boolean;
    searchable?: boolean; onchange?: (id: string) => void;
  } = $props();
  let search = $state('');
  let open = $state(false);
  let highlight = $state<string | null>(null);
  const selected = $derived(models.find((model) => model.id === value));
  const groups = $derived(modelGroups(models, search));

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
      class="field ui-focus-ring flex w-full items-center justify-between gap-2 text-left"
      aria-label={`Show ${label.toLowerCase()} options`}
      {disabled}
    >
      <span class="flex min-w-0 flex-1 items-center gap-2">
        {#if selected}
          <Brand id={modelIconId(selected)} size={16} />
          <span class="min-w-0 flex-1 truncate text-[13px] text-fg-1">{selected.label}</span>
          <span class="shrink-0 text-[11px] tabular-nums text-fg-4">{windowLabel(selected)}</span>
        {:else}
          <span class="min-w-0 flex-1 truncate text-[13px] text-fg-3">{value || 'Select a model…'}</span>
        {/if}
        <ChevronDown class="size-4 shrink-0 text-fg-3" />
      </span>
    </PopoverTrigger>
    <PopoverContent
      side="bottom"
      align="start"
      sideOffset={6}
      collisionPadding={8}
      class="ui-popup w-[min(360px,calc(100vw-2rem))] max-w-[calc(100vw-2rem)] overflow-hidden rounded-xl border border-border-strong bg-surface-2/95 p-0 shadow-popover backdrop-blur-md"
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
            class="w-full border-0 border-b border-border bg-transparent px-3 py-2.5 text-[13px] text-fg-1 outline-none placeholder:text-fg-4"
          />
        {/if}
        <CommandEmpty>
          <p class="px-3 py-4 text-[13px] text-fg-3">No matching models.</p>
        </CommandEmpty>
        <CommandList data-testid="model-viewport" class="max-h-[min(45dvh,360px)] overflow-y-auto p-1">
          {#each groups as [heading, items] (heading)}
            <CommandGroup>
              <CommandGroupLabel class="px-2 pb-1 pt-1.5 text-[11px] font-semibold text-fg-3">{heading}</CommandGroupLabel>
              {#each items as model (model.id)}
                <CommandItem
                  value={model.id}
                  label={model.label}
                  keywords={[model.id, model.provider, windowLabel(model)]}
                  class="flex cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-[13px] text-fg-1 outline-none data-highlighted:bg-surface-3"
                >
                  <Brand id={modelIconId(model)} size={16} />
                  <span class="min-w-0 flex-1 truncate">{model.label} · {windowLabel(model)}{model.stale ? ' · stale' : ''}</span>
                  {#if value === model.id}<Check class="size-3.5 shrink-0 text-brand" />{/if}
                </CommandItem>
              {/each}
            </CommandGroup>
          {/each}
        </CommandList>
      </Command>
    </PopoverContent>
  </Popover>
</div>
