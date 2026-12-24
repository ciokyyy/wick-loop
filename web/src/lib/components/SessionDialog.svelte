<script lang="ts">
  import { DialogBackdrop, DialogClose, DialogContent, DialogDescription, DialogTitle } from '@ui-sdk/svelte/dialog';
  import { Root as Dialog } from '$lib/components/ui/dialog';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import { fadeAt, slideDown } from '$lib/motion';
  import { modelIconId } from '$lib/brands';
  import { modelGroups, windowLabel } from '$lib/models';
  import type { ContextBreakdown, Model } from '$lib/api/types';
  import Brand from './Brand.svelte';
  import ContextDetails from './ContextDetails.svelte';
  import Button from './ui/button.svelte';
  import Segmented from './ui/segmented.svelte';

  let { open = $bindable(false), tab = $bindable<'model' | 'context'>('model'), models = [],
    model = '', thoughtLevel = '', used = null, size = 0, breakdown = null, disabled = false,
    sessionId = '', onapply, oncache }: {
    open?: boolean; tab?: 'model' | 'context'; models?: Model[]; model?: string;
    thoughtLevel?: string; used?: number | null; size?: number; breakdown?: ContextBreakdown | null;
    disabled?: boolean; sessionId?: string;
    onapply: (input: { model: string; thoughtLevel: string }) => Promise<void> | void;
    oncache?: () => void;
  } = $props();
  let picked = $state('');
  let effort = $state('');
  let search = $state('');
  let busy = $state(false);
  let error = $state('');
  const selected = $derived(models.find((item) => item.id === picked));
  const efforts = $derived(selected?.efforts ?? []);
  const groups = $derived(modelGroups(models, search));

  $effect(() => {
    if (open) { picked = model; effort = thoughtLevel; search = ''; error = ''; }
  });
  $effect(() => {
    if (!efforts.includes(effort)) effort = efforts[0] ?? '';
  });


  function navigateTab(event: KeyboardEvent) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    tab = event.key === 'Home' ? 'context' : event.key === 'End' ? 'model' : tab === 'model' ? 'context' : 'model';
    (event.currentTarget as HTMLElement).parentElement?.querySelector<HTMLButtonElement>(`#session-${tab}-tab`)?.focus();
  }

  function blockOutgoingPointer(event: Event) {
    (event.currentTarget as HTMLElement).style.pointerEvents = 'none';
  }

  function restorePointerEvents(event: Event) {
    (event.currentTarget as HTMLElement).style.pointerEvents = '';
  }

  async function apply() {
    busy = true;
    error = '';
    try {
      await onapply({ model: picked, thoughtLevel: effort });
      open = false;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally { busy = false; }
  }
</script>

{#snippet modelItem(item: Model)}
  <button type="button" aria-pressed={picked === item.id} disabled={disabled || busy}
    class="row flex w-full max-sm:min-h-11 items-center gap-2 rounded-lg border px-2 py-2 text-left {picked === item.id ? 'sel border-brand/30 bg-surface-badge' : 'border-transparent'}"
    onclick={() => (picked = item.id)}>
    <Brand id={modelIconId(item)} size={16} />
    <span class="min-w-0 flex-1 truncate text-[13px] text-fg-1">{item.label}</span>
    <span class="shrink-0 text-[12px] tabular-nums text-fg-3">{windowLabel(item)}{item.stale ? ' · stale' : ''}</span>
    {#if picked === item.id}<Check class="size-4 shrink-0 text-brand" />{/if}
  </button>
{/snippet}

{#snippet modelResults()}
  <div class="px-3 pt-3">
    <input class="field text-[13px]" aria-label="Search models" placeholder="Search models…" bind:value={search} />
  </div>
  <div class="scroll-thin min-h-0 flex-1 overflow-y-auto px-3 pt-2 pb-2">
    {#if groups.length === 0}
      <p class="px-2 py-6 text-[13px] text-fg-3">No matching models.</p>
    {:else}
      {#each groups as [heading, items] (heading)}
        <section class="flex flex-col">
          <p class="px-3 pt-2 pb-1 font-mono text-[10px] font-medium tracking-[0.08em] text-fg-4 uppercase">{heading}</p>
          {#each items as item (item.id)}
            {@render modelItem(item)}
          {/each}
        </section>
      {/each}
    {/if}
  </div>
{/snippet}

{#snippet modelFooter()}
  <div class="flex flex-col gap-2 border-t border-white/[0.07] bg-surface-footer px-3 py-3">
    {#if efforts.length}
      <div class="flex flex-col gap-1.5">
        <span class="text-[12px] text-fg-3">Reasoning effort</span>
        <Segmented
          label="Reasoning effort"
          items={efforts.map((option) => ({ value: option, label: option }))}
          value={effort}
          disabled={disabled || busy}
          onValueChange={(next) => (effort = next)}
        />
      </div>
    {:else}
      <p class="text-[12px] text-fg-3">This model has no configurable reasoning effort.</p>
    {/if}
    <p class="text-[12px] text-fg-3">{selected?.image_input ? 'Supports image attachments' : 'Text-only model'}{selected?.stale ? ' · catalogue is stale' : ''}</p>
    {#if disabled}<p class="text-[12px] text-fg-3">Model settings can be changed when this Session is idle.</p>{/if}
    {#if error}<p role="alert" class="text-[12px] text-status-failed">{error}</p>{/if}
  </div>
  <div class="flex justify-end gap-2 border-t border-white/[0.07] bg-surface-footer px-3 py-2">
    <Button onclick={() => (open = false)}>Cancel</Button>
    <Button variant="primary" disabled={disabled || busy} onclick={() => void apply()}>Apply</Button>
  </div>
{/snippet}

{#snippet modelPanel()}
  <div id="session-model-panel" role="tabpanel" aria-labelledby="session-model-tab" in:slideDown|global={{ step: 'fast' }} out:fadeAt|global={{ step: 'instant' }} onoutrostart={blockOutgoingPointer} onintrostart={restorePointerEvents} class="flex min-h-0 flex-1 flex-col">
    {@render modelResults()}
    {@render modelFooter()}
  </div>
{/snippet}

{#snippet contextPanel()}
  <div id="session-context-panel" role="tabpanel" aria-labelledby="session-context-tab" in:slideDown|global={{ step: 'fast' }} out:fadeAt|global={{ step: 'instant' }} onoutrostart={blockOutgoingPointer} onintrostart={restorePointerEvents} class="scroll-thin min-h-0 flex-1 overflow-y-auto px-3 py-3">
    <ContextDetails {used} {size} {breakdown} {oncache} {sessionId} />
  </div>
{/snippet}

<Dialog bind:open>
  <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/60" />
  <DialogContent
    class="ui-popup session-dialog fixed inset-0 z-50 m-auto flex h-fit max-h-[calc(100dvh-2rem)] w-[min(92vw,560px)] flex-col overflow-hidden rounded-3xl border border-white/[0.14] bg-surface-popover shadow-popover backdrop-blur-2xl max-sm:inset-x-0 max-sm:top-auto max-sm:bottom-0 max-sm:m-0 max-sm:h-auto max-sm:max-h-[85dvh] max-sm:w-full max-sm:rounded-b-none max-sm:rounded-t-2xl max-sm:safe-pb"
  >
    <div class="mx-auto mt-2 h-1 w-9 shrink-0 rounded-full bg-border-strong sm:hidden" aria-hidden="true"></div>
    <div class="flex items-center justify-between gap-1 px-3 pt-2 pb-2 sm:pt-3">
      <DialogTitle class="text-[13px] font-semibold text-fg-1">Session</DialogTitle>
      <DialogClose class="icon-btn" aria-label="Close session dialog"><X class="size-4" /></DialogClose>
    </div>
    <DialogDescription class="sr-only">Choose a model and reasoning effort, or inspect the context sent through the proxy.</DialogDescription>
    <div class="px-3">
      <div class="flex gap-5 border-b border-border" role="tablist" aria-label="Session details">
        <button class="-mb-px border-b-2 border-transparent pt-1 pb-2 max-sm:min-h-11 text-[13px] text-fg-3 aria-selected:border-brand aria-selected:font-semibold aria-selected:text-fg-1" role="tab" tabindex={tab === 'context' ? 0 : -1} onkeydown={navigateTab} aria-selected={tab === 'context'} aria-controls="session-context-panel" id="session-context-tab" onclick={() => (tab = 'context')}>Context</button>
        <button class="-mb-px border-b-2 border-transparent pt-1 pb-2 max-sm:min-h-11 text-[13px] text-fg-3 aria-selected:border-brand aria-selected:font-semibold aria-selected:text-fg-1" role="tab" tabindex={tab === 'model' ? 0 : -1} onkeydown={navigateTab} aria-selected={tab === 'model'} aria-controls="session-model-panel" id="session-model-tab" onclick={() => (tab = 'model')}>Model</button>
      </div>
    </div>
    <div class="ui-mobile-stage min-h-0 flex-1 grid-cols-1 grid-rows-1 [&>*]:col-start-1 [&>*]:row-start-1">
      {#if tab === 'model'}{@render modelPanel()}{/if}
      {#if tab === 'context'}{@render contextPanel()}{/if}
    </div>
  </DialogContent>
</Dialog>

