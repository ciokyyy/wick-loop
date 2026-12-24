<script lang="ts">
  import { tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import X from '@lucide/svelte/icons/x';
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
  import { DialogBackdrop, DialogContent, DialogTitle } from '@ui-sdk/svelte/dialog';
  import { Root as Dialog } from '$lib/components/ui/dialog';
  import { modelIconId } from '$lib/brands';
  import { modelGroups, windowLabel } from '$lib/models';
  import type { Model, ModelCost } from '$lib/api/types';
  import Brand from './Brand.svelte';
  import Segmented from './ui/segmented.svelte';

  let { models = [], value = $bindable(''), label = 'Model', disabled = false,
    searchable = true, efforts = [], effort = '', oneffort, onchange }: {
    models?: Model[]; value?: string; label?: string; disabled?: boolean;
    searchable?: boolean; efforts?: string[]; effort?: string;
    oneffort?: (value: string) => void; onchange?: (id: string) => void;
  } = $props();
  let search = $state('');
  let open = $state(false);
  let highlight = $state<string | null>(null);
  let listWrap = $state<HTMLDivElement | null>(null);
  const selected = $derived(models.find((model) => model.id === value));
  const groups = $derived(modelGroups(models, search));
  const fullScreen = $derived(models.length >= 100);
  const panelClass = $derived(`ui-popup fixed inset-0 z-[60] flex h-full w-full max-w-none flex-col overflow-hidden rounded-none border-0 bg-surface-popover/98 p-0 text-fg-1 shadow-popover backdrop-blur-2xl ${fullScreen ? '' : 'sm:inset-0 sm:m-auto sm:h-fit sm:max-h-[min(84dvh,760px)] sm:w-[min(92vw,720px)] sm:max-w-[720px] sm:rounded-2xl sm:border sm:border-white/[0.14]'}`);

  const priceLabel = (cost: ModelCost | null | undefined) =>
    cost ? `$${cost.inputPerM}/$${cost.outputPerM} per M` : '';

  $effect(() => {
    if (!open) return;
    void value;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      listWrap?.querySelector<HTMLElement>('[data-selected="true"]')?.scrollIntoView({ block: 'center' });
    });
    return () => {
      cancelled = true;
    };
  });

  function choose(id: string) {
    if (id === value) {
      open = false;
      search = '';
      highlight = null;
      return;
    }
    value = id;
    search = '';
    highlight = null;
    open = false;
    onchange?.(id);
  }
</script>

<div class="flex flex-col gap-1.5 text-[12px] text-fg-3">
  <span>{label}</span>
  <button
    type="button"
    class="ui-press flex h-9 max-sm:min-h-11 w-full items-center justify-between gap-2 rounded-xl border border-white/[0.08] bg-surface-input px-2.5 text-left transition-colors hover:border-white/[0.14] hover:bg-surface-raised"
    aria-label={`Show ${label.toLowerCase()} options`}
    aria-haspopup="dialog"
    aria-expanded={open}
    {disabled}
    onclick={() => (open = true)}
  >
    <span class="flex min-w-0 flex-1 items-center gap-2">
      {#if selected}
        <Brand id={modelIconId(selected)} size={16} />
        <span class="min-w-0 flex-1 truncate text-[12px] text-fg-1">{selected.label}</span>
        <span class="shrink-0 font-mono text-[11px] tabular-nums text-fg-4">{windowLabel(selected)}</span>
      {:else}
        <span class="min-w-0 flex-1 truncate text-[12px] text-fg-3">{value || 'Select a model…'}</span>
      {/if}
      <ChevronDown class="size-4 shrink-0 text-fg-3" />
    </span>
  </button>
  <Dialog nested open={open} onOpenChange={(next) => { open = next; if (!next) { search = ''; highlight = null; } }}>
    <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/55 backdrop-blur-[3px]" />
    <DialogContent
      class={panelClass}
      data-fullscreen={fullScreen ? 'true' : undefined}
    >
      <div class="flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.07] px-3 py-2">
        <DialogTitle class="text-[12px] font-semibold text-fg-2">{label}</DialogTitle>
        <button type="button" class="ui-press inline-flex h-8 items-center rounded-lg border border-white/[0.1] px-2 text-[11px] text-fg-2 hover:text-fg-1" aria-label="Close model picker" onclick={() => { open = false; search = ''; highlight = null; }}><X class="size-3.5" /></button>
      </div>
      <Command
        bind:value={highlight}
        bind:query={search}
        autoHighlight
        onAction={(id) => choose(id)}
        class="flex min-h-0 flex-1 flex-col rounded-none border-0 bg-transparent"
      >
        {#if searchable}
          <CommandInput
            aria-label={label}
            placeholder="Search models…"
            class="h-11 w-full shrink-0 border-0 border-b border-white/[0.07] bg-transparent px-3 text-[12px] text-fg-1 outline-none placeholder:text-fg-4"
          />
        {/if}
        <CommandEmpty>
          <EmptyState icon={Search} title="No matching models." description="Try another search." />
        </CommandEmpty>
        <div bind:this={listWrap} class="flex min-h-0 flex-1 flex-col">
          <CommandList data-testid="model-viewport" class="min-h-0 flex-1 overflow-y-auto p-1.5">
            {#each groups as [heading, items] (heading)}
              <CommandGroup>
                <CommandGroupLabel class="px-2 pb-1 pt-1.5 font-mono text-[10px] font-semibold tracking-[0.08em] text-fg-4 uppercase">{heading}</CommandGroupLabel>
                {#each items as model (model.id)}
                  <CommandItem
                    value={model.id}
                    label={model.label}
                    keywords={[model.id, model.provider, windowLabel(model)]}
                    data-selected={value === model.id ? 'true' : undefined}
                    class="flex max-sm:min-h-11 cursor-pointer items-center gap-2 rounded-lg border border-transparent px-2 py-1.5 text-[12px] text-fg-1 outline-none data-highlighted:border-brand/30 data-highlighted:bg-surface-badge {value === model.id ? 'border-brand/30 bg-surface-badge' : ''}"
                  >
                    <Brand id={modelIconId(model)} size={16} />
                    <span class="min-w-0 flex-1">
                      <span class="block truncate">{model.label} · {windowLabel(model)}{model.stale ? ' · stale' : ''}</span>
                      {#if priceLabel(model.cost)}<span class="block font-mono text-[10px] text-fg-4">{priceLabel(model.cost)}</span>{/if}
                    </span>
                    {#if value === model.id}
                      <span data-check="true" class="grid size-4 shrink-0 place-items-center">
                        <Check class="size-3.5 text-accent-local-fg" />
                      </span>
                    {/if}
                  </CommandItem>
                {/each}
              </CommandGroup>
            {/each}
          </CommandList>
        </div>
      </Command>
      {#if efforts.length > 0}
        <div class="flex shrink-0 items-center justify-between gap-2 border-t border-white/[0.08] bg-surface-footer px-3 py-2.5">
          <span class="font-mono text-[10.5px] uppercase tracking-[0.06em] text-fg-soft">Reasoning</span>
          <Segmented
            label="Reasoning effort"
            items={efforts.map((option) => ({ value: option, label: option }))}
            value={effort}
            class="rounded-lg border-transparent bg-surface-2 p-0.5 font-mono text-[10.5px] shadow-none"
            indicatorClass="rounded-md border-transparent bg-brand/20 shadow-none"
            itemClass="h-auto rounded-md px-2 py-0.5 data-[checked]:font-semibold data-[checked]:text-accent-local-fg data-[unchecked]:text-fg-soft data-[unchecked]:hover:text-fg-1"
            onValueChange={(next) => oneffort?.(next)}
          />
        </div>
      {/if}
    </DialogContent>
  </Dialog>
</div>
