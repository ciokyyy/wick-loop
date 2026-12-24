<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { expandSlash, resolveComposerAction, shouldSend, slashQuery } from '$lib/composer';
  import { MAX_IMAGES, pickImages, splitAttachments, type ImageAttachment, type RejectReason } from '$lib/images';
  import { api } from '$lib/api';
  import { insertAt, readDraftVoice, writeDraftVoice } from '$lib/voice';
  import { createVoiceInput } from '$lib/voiceInput.svelte';
  import { takeComposerInsert } from '$lib/composerInsert.svelte';
  import { collapse, fadeAt, flip, flipAnimation, flipReady, MOTION_CLASS, popPanel, rise, slideDown, staggerDelay } from '$lib/motion';
  import { cn } from '$lib/utils';
  import ContextRing from './ContextRing.svelte';
  import Brand from './Brand.svelte';
  import Icon from './Icon.svelte';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Tooltip from './ui/tooltip.svelte';
  import Segmented from './ui/segmented.svelte';
  import { formatPluginContextPrefix, type ComposerContextChip } from '$lib/plugins/hostApi';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { resolveIcon, type ActionSlotItem } from '$lib/plugins/types';
  import { DialogBackdrop, DialogContent, DialogTitle } from '@ui-sdk/svelte/dialog';
  import { Root as Dialog } from '$lib/components/ui/dialog';
  import { Command, CommandEmpty, CommandGroup, CommandGroupLabel, CommandInput, CommandItem, CommandList } from '@ui-sdk/svelte/command';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import { modelGroups, windowLabel } from '$lib/models';
  import { modelIconId } from '$lib/brands';
  import type { Model, ModelCost } from '$lib/api/types';
  let {
    sessionId = '',
    working = false,
    disabled = false,
    contextUsed = null,
    contextSize = 0,
    model = '',
    providerIcon = '',
    effort = '',
    starters = [],
    imageInput = true,
    contextChips = [],
    composerActions = [],
    onRemoveContextChip,
    onRestoreContextChips,
    onClearContextChips,
    ondetails,
    onsubmit,
    oncancel,
    modelId = '',
    models = [],
    onselectmodel,
    seed = $bindable<string | null>(null)
  }: {
    sessionId?: string;
    working?: boolean;
    disabled?: boolean;
    contextUsed?: number | null;
    contextSize?: number;
    model?: string;
    providerIcon?: string;
    effort?: string;
    starters?: { label: string; text: string }[];
    imageInput?: boolean;
    contextChips?: ComposerContextChip[];
    composerActions?: ActionSlotItem[];
    onRemoveContextChip?: (pluginId: string, id: string) => void;
    onRestoreContextChips?: (chips: ComposerContextChip[]) => void;
    onClearContextChips?: () => void;
    ondetails?: (tab: 'model' | 'context') => void;
    onsubmit: (text: string, files: File[], voice?: boolean) => Promise<void> | void;
    oncancel: () => Promise<void> | void;
    modelId?: string;
    models?: Model[];
    onselectmodel?: (input: { model: string; thoughtLevel: string }) => Promise<void> | void;
    seed?: string | null;
  } = $props();

  let text = $state(readDraft());
  let hasVoice = $state(readDraftVoice(sessionId));

  function readDraft() {
    try { return sessionId ? localStorage.getItem(`wick-loop:draft:${sessionId}`) ?? '' : ''; }
    catch { return ''; }
  }

  $effect(() => {
    if (!sessionId) return;
    try {
      const key = `wick-loop:draft:${sessionId}`;
      if (text) localStorage.setItem(key, text);
      else localStorage.removeItem(key);
      writeDraftVoice(sessionId, text ? hasVoice : false);
    } catch { errors = ['Draft could not be saved in this browser.']; }
  });
  let attachments = $state<ImageAttachment<File>[]>([]);
  /** Non-image files: no limit, no preview, saved by the daemon instead of sent to the model. */
  let documents = $state<File[]>([]);
  let errors = $state<string[]>([]);
  let dragging = $state(false);
  let textarea = $state<HTMLTextAreaElement | null>(null);
  let picker = $state<HTMLInputElement | null>(null);
  const transcribeEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.transcribe'));
  const voice = createVoiceInput({
    insert: (spoken) => {
      const start = textarea?.selectionStart ?? text.length;
      const end = textarea?.selectionEnd ?? text.length;
      text = insertAt(text, start, end, spoken);
      hasVoice = true;
    },
    onError: (message) => { errors = [message]; }
  });
  const busy = $derived(voice.busy);
  const recording = $derived(voice.recording);

  const action = $derived(resolveComposerAction(working));
  let modelPickerOpen = $state(false);
  let modelSearch = $state('');
  let modelHighlight = $state<string | null>(null);
  let pickerListWrap = $state<HTMLDivElement | null>(null);
  const pickerGroups = $derived(modelGroups(models, modelSearch));
  const pickerFullScreen = $derived(models.length >= 100);
  const pickerPanelClass = $derived(`ui-popup fixed inset-0 z-[60] flex h-full w-full max-w-none flex-col overflow-hidden rounded-none border-0 bg-surface-popover/98 p-0 text-fg-1 shadow-popover backdrop-blur-2xl ${pickerFullScreen ? '' : 'sm:inset-0 sm:m-auto sm:h-fit sm:max-h-[min(84dvh,760px)] sm:w-[min(92vw,720px)] sm:max-w-[720px] sm:rounded-2xl sm:border sm:border-white/[0.14]'}`);
  const pickerActive = $derived(models.find((entry) => entry.id === modelId) ?? models.find((entry) => entry.label === model) ?? null);
  const activeEfforts = $derived(pickerActive?.efforts ?? []);
  const modelPillClass = 'ui-press inline-flex h-10 min-w-0 max-w-[175px] flex-1 items-center gap-1.5 rounded-full border border-white/[0.09] bg-surface-pill py-1 pr-2.5 pl-2 text-[12px] text-fg-2 transition-colors hover:bg-surface-hover-strong hover:text-fg-1 sm:h-8 sm:max-w-none sm:flex-none';

  $effect(() => {
    if (seed === null) return;
    text = seed;
    hasVoice = readDraftVoice(sessionId);
    seed = null;
    void tick().then(() => textarea?.focus());
  });
  $effect(() => {
    if (!sessionId) return;
    const pending = takeComposerInsert(sessionId);
    if (!pending) return;
    const draft = untrack(() => text);
    const box = textarea;
    const start = box?.selectionStart ?? draft.length;
    const end = box?.selectionEnd ?? start;
    const next = insertAt(draft, start, end, pending);
    const caret = start + next.length - draft.length + end - start;
    text = next;
    void tick().then(() => {
      textarea?.focus();
      textarea?.setSelectionRange(caret, caret);
    });
  });
  $effect(() => {
    if (!modelPickerOpen) return;
    void modelId;
    void modelSearch;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      pickerListWrap?.querySelector<HTMLElement>('[data-active="true"]')?.scrollIntoView({ block: 'center' });
    });
    return () => {
      cancelled = true;
    };
  });

  const priceLabel = (cost: ModelCost | null | undefined) =>
    cost ? `$${cost.inputPerM}/$${cost.outputPerM} per M` : '';

  async function runModelUpdate(input: { model: string; thoughtLevel: string }) {
    try {
      errors = [];
      await onselectmodel?.(input);
    } catch (cause) {
      errors = [cause instanceof Error ? cause.message : String(cause)];
    }
  }

  function choosePickerModel(nextId: string) {
    const next = models.find((entry) => entry.id === nextId);
    modelPickerOpen = false;
    modelSearch = '';
    modelHighlight = null;
    if (!next || next.id === pickerActive?.id) return;
    const level = next.efforts.includes(effort) ? effort : (next.efforts[0] ?? '');
    void runModelUpdate({ model: next.id, thoughtLevel: level });
  }

  function chooseEffort(option: string) {
    if (!pickerActive) return;
    void runModelUpdate({ model: pickerActive.id, thoughtLevel: option });
  }
  let cursor = $state(0);
  let hits = $state<{ name: string; description: string }[]>([]);
  let known = $state<string[]>([]);
  let listFailed = $state(false);
  let menuIndex = $state(0);
  let request = 0;
  const word = $derived(text.startsWith('/') ? slashQuery(text, 0) : null);
  const query = $derived(slashQuery(text, cursor));
  const menuOpen = $derived(query !== null && hits.length > 0);

  $effect(() => {
    const value = word;
    if (value === null || !pluginStore.loaded || !pluginStore.isEnabled('plugin.skills')) {
      hits = [];
      known = [];
      listFailed = false;
      return;
    }
    const mine = ++request;
    const timer = setTimeout(async () => {
      try {
        const found = await api.listSkills(null, value, 10);
        if (mine !== request) return;
        hits = found.map((skill) => ({ name: skill.name, description: skill.description }));
        known = found.map((skill) => skill.name);
        listFailed = false;
        menuIndex = 0;
      } catch {
        if (mine !== request) return;
        hits = [];
        known = [];
        listFailed = true;
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  function trackCursor(event: Event) {
    const box = event.currentTarget as HTMLTextAreaElement;
    cursor = box.selectionStart ?? box.value.length;
    if (box.value === '' && hasVoice) hasVoice = false;
  }

  async function pick(name: string) {
    const space = text.search(/\s/);
    text = `/${name}${space === -1 ? ' ' : text.slice(space)}`;
    hits = [];
    await tick();
    textarea?.focus();
    textarea?.setSelectionRange(name.length + 2, name.length + 2);
    cursor = name.length + 2;
  }
  const canSend = $derived(
    !disabled && !busy && (!!text.trim() || attachments.length > 0 || documents.length > 0)
  );

  $effect(() => {
    void text;
    if (!textarea) return;
    textarea.style.height = 'auto';
    textarea.style.height = `${Math.min(textarea.scrollHeight, 200)}px`;
  });

  const reasonText = (reason: RejectReason) =>
    reason === 'size'
      ? 'is over 10 MB and was not attached.'
      : reason === 'type'
        ? 'is not a PNG, JPEG, WebP or GIF image.'
        : `was not attached (limit ${MAX_IMAGES}).`;

  onDestroy(() => {
    clearAttachments();
    voice.cancel();
  });

  function addFiles(files: Iterable<File>) {
    const split = splitAttachments(files);
    documents = [...documents, ...split.files];
    const images = imageInput ? split.images : [];
    const result = pickImages(attachments, images);
    errors = [
      ...(imageInput || !split.images.length
        ? []
        : ['This model does not support images. Choose an image-capable model.']),
      ...result.rejected.map(({ name, reason }) => `${name} ${reasonText(reason)}`)
    ];
    attachments = [
      ...attachments,
      ...result.accepted.map(({ file }) => ({ file, url: URL.createObjectURL(file) }))
    ];
  }

  function removeAt(index: number) {
    const item = attachments[index];
    if (item?.url) URL.revokeObjectURL(item.url);
    attachments = attachments.filter((_, i) => i !== index);
  }

  function removeDocument(index: number) {
    documents = documents.filter((_, i) => i !== index);
  }

  function clearAttachments() {
    for (const item of attachments) if (item.url) URL.revokeObjectURL(item.url);
    attachments = [];
    documents = [];
  }

  async function submit() {
    if (!canSend) return;
    if (attachments.length && !imageInput) {
      errors = ['This model does not support images. Remove attachments or choose another model.'];
      return;
    }
    const draftText = text;
    const draftVoice = hasVoice;
    const sentChips = contextChips.map((chip) => ({ ...chip }));
    const expanded = expandSlash(text.trim(), known);
    const body = formatPluginContextPrefix(sentChips) + expanded;
    const sent = [...attachments.map((item) => item.file), ...documents];
    text = '';
    clearAttachments();
    hasVoice = false;
    errors = [];
    onClearContextChips?.();
    try {
      if (draftVoice) await onsubmit(body, sent, true);
      else await onsubmit(body, sent);
    } catch (error) {
      errors = [error instanceof Error ? error.message : String(error)];
      if (sentChips.length > 0) onRestoreContextChips?.(sentChips);
      if (!text && attachments.length === 0 && documents.length === 0) {
        text = draftText;
        hasVoice = draftVoice;
        const split = splitAttachments(sent);
        attachments = split.images.map((file) => ({ file, url: URL.createObjectURL(file) }));
        documents = split.files;
      }
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (menuOpen) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        const step = event.key === 'ArrowDown' ? 1 : -1;
        menuIndex = (menuIndex + step + hits.length) % hits.length;
        return;
      }
      if (event.key === 'Enter' || event.key === 'Tab') {
        event.preventDefault();
        const hit = hits[menuIndex];
        if (hit) void pick(hit.name);
        return;
      }
      if (event.key === 'Escape') {
        event.preventDefault();
        hits = [];
        return;
      }
    }
    if (shouldSend(event)) {
      event.preventDefault();
      void submit();
    }
  }

  function onpaste(event: ClipboardEvent) {
    const files = Array.from(event.clipboardData?.files ?? []);
    if (files.length) {
      event.preventDefault();
      addFiles(files);
    }
  }

  function ondrop(event: DragEvent) {
    event.preventDefault();
    dragging = false;
    addFiles(Array.from(event.dataTransfer?.files ?? []));
  }

</script>

{#snippet modelPillContent()}
  {#if providerIcon}<span class="shrink-0"><Brand id={providerIcon} size={16} /></span>{:else}<Sparkles class="size-3.5 shrink-0 text-brand" />{/if}
  <span class="min-w-0 truncate">{model || 'Model'}</span>
  {#if effort}<span class="hidden shrink-0 rounded-full bg-surface-pill-strong px-1.5 py-px font-mono text-[9.5px] font-medium tracking-[0.04em] text-accent-local-fg uppercase min-[410px]:inline">{effort}</span>{/if}
{/snippet}

<div class="mx-auto w-full max-w-[820px] px-4 pt-2 pb-[max(1rem,env(safe-area-inset-bottom))]">
  <div class="relative w-full">
    {#if menuOpen}
      <ul
        role="listbox"
        aria-label="Skills"
        class="absolute bottom-full left-0 right-0 z-30 mb-2 max-h-56 overflow-y-auto rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-1.5 text-[13px] shadow-[0_24px_60px_-20px_rgba(0,0,0,0.8)] backdrop-blur-xl"
      >
        {#each hits as hit, index (hit.name)}
          <li role="option" aria-selected={index === menuIndex}>
            <button
              type="button"
              class={cn('flex w-full min-w-0 items-baseline gap-2 rounded-xl px-2.5 py-1.5 text-left', index === menuIndex && 'bg-surface-highlight')}
              onclick={() => void pick(hit.name)}
            >
              <span class="shrink-0 font-medium">/{hit.name}</span>
              <span class="truncate text-fg-3">{hit.description}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if listFailed}
      <p class="mb-1 px-2 text-[12px] text-fg-3">skill list unavailable</p>
    {/if}

    {#if errors.length}
      <div
        class="mb-2 rounded-xl border border-status-failed px-3 py-1.5 text-[12px]"
        style="background:var(--tool-failed-tint);color:var(--failed-fg)"
        transition:slideDown
      >
        {#each errors as error, index (index)}<p>{error}</p>{/each}
      </div>
    {/if}

    {#if attachments.length}
      <div class="mb-2.5 flex flex-wrap gap-2.5 pt-2" transition:collapse>
        {#each attachments as item, index (item.url)}
          <div
            class="group relative"
            use:flipReady
            animate:flip={flipAnimation()}
            transition:popPanel
          >
            <div class="overflow-hidden rounded-xl border border-border bg-surface-1 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)]">
              <img
                src={item.url}
                alt={item.file.name}
                class="h-16 w-16 object-cover transition-transform duration-[var(--dur-fast)] group-hover:scale-105 motion-reduce:transition-none"
              />
            </div>
            <button
              type="button"
              class="ui-press absolute -right-1.5 -top-1.5 grid h-5 w-5 place-items-center rounded-full border border-border-strong bg-surface-3/95 text-[12px] leading-none text-fg-1 shadow-popover backdrop-blur-sm hover:bg-surface-3"
              aria-label={`Remove ${item.file.name}`}
              onclick={() => removeAt(index)}
            >×</button>
          </div>
        {/each}
      </div>
    {/if}

    {#if documents.length}
      <div class="mb-2 flex flex-wrap gap-2" transition:collapse>
        {#each documents as file, index (file)}
          <span
            class="flex min-w-0 items-center gap-1 rounded-lg border border-border bg-surface-2 py-1 pl-2 pr-1 text-[12px]"
            use:flipReady
            animate:flip={flipAnimation()}
            transition:popPanel
          >
            <span class="max-w-[200px] truncate">{file.name}</span>
            <button
              class="ui-press grid h-5 w-5 shrink-0 place-items-center rounded-full text-[12px] leading-none hover:bg-surface-3"
              aria-label={`Remove ${file.name}`}
              onclick={() => removeDocument(index)}
            >×</button>
          </span>
        {/each}
      </div>
    {/if}

    {#if starters.length > 0 && !text}
      <div class="mb-2 flex min-w-0 flex-wrap items-center justify-center gap-1.5 max-sm:flex-nowrap max-sm:justify-start max-sm:overflow-x-auto max-sm:[scrollbar-width:none] max-sm:[mask-image:linear-gradient(to_right,black_calc(100%-28px),transparent)]" aria-label="Starter prompts">
        <span class="shrink-0 whitespace-nowrap text-[11px] text-fg-4">Start with</span>
        {#each starters as starter, index (starter.label)}
          <button type="button" class="press shrink-0 max-sm:min-h-11 whitespace-nowrap rounded-full border border-border-strong/60 bg-surface-1 px-2.5 py-1 text-[11px] text-fg-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)] transition-[color,background-color,border-color,transform] hover:-translate-y-px hover:border-border-strong hover:text-fg-1" in:rise={{ delay: staggerDelay(index) }}
            onclick={() => { text = starter.text; hasVoice = false; textarea?.focus(); }}>{starter.label}</button>
        {/each}
      </div>
    {/if}
    <div
      class={cn('composer-card relative rounded-2xl border border-white/[0.13] bg-surface-panel/95 p-2.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.08),0_20px_50px_-24px_rgba(0,0,0,0.9)] backdrop-blur-xl transition-[border-color,box-shadow] focus-within:border-brand/45', dragging && 'border-brand')}
      role="group"
      ondragover={(event) => {
        event.preventDefault();
        dragging = true;
      }}
      ondragleave={() => (dragging = false)}
      {ondrop}
    >
      {#if working}
        <div data-testid="composer-beam" aria-hidden="true" class="composer-beam working pointer-events-none absolute -inset-px rounded-[inherit]"></div>
      {/if}
      {#if voice.state !== 'idle'}
        <div class="flex min-w-0 items-center gap-2 px-2 pb-1 pt-2 text-[12px]" role="status" aria-live="polite">
          <span class="relative flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
            {#if voice.state === 'recording'}<span class="{MOTION_CLASS.radarRing} absolute -inset-1 rounded-full border border-status-failed/50"></span>{/if}
            <span class={cn('h-1.5 w-1.5 rounded-full', voice.state === 'transcribing' ? 'animate-pulse bg-status-working' : 'bg-status-failed', voice.state === 'recording' && MOTION_CLASS.radarCore)}></span>
          </span>
          <span class="shrink-0 text-fg-2">
            {#if voice.state === 'recording'}Recording {voice.clock} · tap the mic to stop
            {:else if voice.state === 'transcribing'}Transcribing…
            {:else}Transcription failed{/if}
          </span>
          {#if voice.state === 'failed'}
            <span class="min-w-0 flex-1 truncate text-fg-3">{voice.error}</span>
            <button type="button" class="chip ui-press shrink-0 hover:bg-surface-3" onclick={() => void voice.retry()}>Retry</button>
            <button type="button" class="chip ui-press shrink-0 hover:bg-surface-3" onclick={voice.discard}>Discard</button>
          {/if}
        </div>
      {/if}
      {#if contextChips.length > 0}
        <div class="flex flex-wrap items-center gap-1.5 px-2 pb-1 pt-2" aria-label="Plugin context">
          {#each contextChips as chip (chip.pluginId + ':' + chip.id)}
            <span class="chip inline-flex min-w-0 items-center gap-1">
              <span class="max-w-[200px] truncate">{chip.label}</span>
              {#if chip.truncated}<span class="text-[10px] text-fg-4">truncated</span>{/if}
              <button
                type="button"
                class="grid h-4 w-4 shrink-0 place-items-center rounded-full text-[11px] leading-none hover:bg-surface-3"
                aria-label={`Remove ${chip.label}`}
                onclick={() => onRemoveContextChip?.(chip.pluginId, chip.id)}
              >×</button>
            </span>
          {/each}
        </div>
      {/if}
      <label class="sr-only" for="composer-text">Message</label>
      <div class="relative">
        <textarea
          id="composer-text"
          bind:this={textarea}
          bind:value={text}
          rows="2"
          class="min-h-[54px] w-full resize-none bg-transparent px-2 py-1 text-base outline-none max-sm:placeholder:text-transparent sm:text-[15px]"
          placeholder={working
            ? 'Steer the agent. It reaches the model with the next tool result.'
            : 'Message the agent. Enter sends, Shift+Enter adds a line.'}
          {disabled}
          {onkeydown}
          {onpaste}
          oninput={trackCursor}
          onclick={trackCursor}
          onkeyup={trackCursor}
        ></textarea>
        <span aria-hidden="true" class="phone-hint pointer-events-none absolute top-1 left-2 text-base text-fg-4">
          {working ? 'Steer the agent…' : 'Message the agent…'}
        </span>
      </div>
      <div class="flex min-w-0 flex-nowrap items-center justify-between gap-1.5 border-t border-white/[0.06] px-1 pt-2 max-sm:gap-1 max-sm:px-0">
        <div class="flex min-w-0 flex-1 items-center gap-1 sm:flex-none sm:gap-1.5">
          {#if models.length > 0}
            <button
              type="button"
              class={modelPillClass}
              aria-label="Choose model and reasoning effort"
              title="Model and reasoning effort"
              aria-haspopup="dialog"
              aria-expanded={modelPickerOpen}
              onclick={() => (modelPickerOpen = true)}
            >
              {@render modelPillContent()}
            </button>
            <Dialog open={modelPickerOpen} onOpenChange={(next) => { modelPickerOpen = next; if (!next) { modelSearch = ''; modelHighlight = null; } }}>
              <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/55 backdrop-blur-[3px]" />
              <DialogContent
                class={pickerPanelClass}
                data-fullscreen={pickerFullScreen ? 'true' : undefined}
              >
                <div class="flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.07] px-3 py-2">
                  <DialogTitle class="text-[12px] font-semibold text-fg-2">Model picker</DialogTitle>
                  <button type="button" class="ui-press inline-flex h-8 items-center rounded-lg border border-white/[0.1] px-2 text-[11px] text-fg-2 hover:text-fg-1" aria-label="Close model picker" onclick={() => { modelPickerOpen = false; modelSearch = ''; modelHighlight = null; }}><X class="size-3.5" /></button>
                </div>
                <Command
                  bind:value={modelHighlight}
                  bind:query={modelSearch}
                  autoHighlight
                  onAction={(id) => choosePickerModel(id)}
                  class="flex min-h-0 flex-1 flex-col rounded-none border-0 bg-transparent"
                >
                  <CommandInput
                    aria-label="Search models"
                    placeholder="Filter models across providers…"
                    class="h-11 w-full shrink-0 border-0 border-b border-white/[0.07] bg-transparent px-3 text-[12px] text-fg-1 outline-none placeholder:text-fg-4"
                  />
                  <CommandEmpty>
                    <p class="px-3 py-4 text-[13px] text-fg-3">No matching models.</p>
                  </CommandEmpty>
                  <div bind:this={pickerListWrap} class="flex min-h-0 flex-1 flex-col">
                    <CommandList data-testid="composer-model-list" class="min-h-0 flex-1 overflow-y-auto p-1.5">
                    {#each pickerGroups as [heading, items] (heading)}
                      <CommandGroup>
                        <CommandGroupLabel class="px-2 pt-1.5 pb-1 font-mono text-[9.5px] font-semibold tracking-[0.08em] text-fg-faint uppercase">{heading}</CommandGroupLabel>
                        {#each items as entry (entry.id)}
                          <CommandItem
                            data-active={pickerActive?.id === entry.id ? 'true' : undefined}
                            data-selected={pickerActive?.id === entry.id ? 'true' : undefined}
                            value={entry.id}
                            label={entry.label}
                            keywords={[entry.id, entry.provider, windowLabel(entry)]}
                            class="flex max-sm:min-h-11 cursor-pointer items-center gap-2.5 rounded-lg border border-transparent px-2 py-1.5 text-[12px] text-fg-1 outline-none data-highlighted:border-brand/30 data-highlighted:bg-surface-badge {pickerActive?.id === entry.id ? 'border-brand/30 bg-surface-badge' : ''}"
                          >
                            <Brand id={modelIconId(entry)} size={16} />
                            <span class="min-w-0 flex-1">
                              <span class="block truncate font-display text-[12px] font-medium">{entry.label} · {windowLabel(entry)}{entry.stale ? ' · stale' : ''}</span>
                              {#if priceLabel(entry.cost)}<span class="mt-0.5 inline-flex rounded-md border border-white/[0.06] bg-white/[0.04] px-1.5 py-px font-mono text-[9.5px] text-fg-4">{priceLabel(entry.cost)}</span>{/if}
                            </span>
                            {#if pickerActive?.id === entry.id}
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
                {#if activeEfforts.length > 0}
                  <div class="flex shrink-0 items-center justify-between gap-2 border-t border-white/[0.08] bg-surface-footer px-3 py-2.5">
                    <span class="font-mono text-[10.5px] tracking-[0.06em] text-fg-soft uppercase">Reasoning</span>
                    <Segmented
                      label="Reasoning effort"
                      items={activeEfforts.map((option) => ({ value: option, label: option }))}
                      value={effort}
                      class="rounded-lg border-transparent bg-surface-2 p-0.5 font-mono text-[10.5px] shadow-none"
                      indicatorClass="rounded-md border-transparent bg-brand/20 shadow-none"
                      itemClass="h-auto rounded-md px-2 py-0.5 data-[checked]:font-semibold data-[checked]:text-accent-local-fg data-[unchecked]:text-fg-soft data-[unchecked]:hover:text-fg-1"
                      onValueChange={(next) => chooseEffort(next)}
                    />
                  </div>
                {/if}
              </DialogContent>
            </Dialog>
          {:else}
            <button
              type="button"
              class={modelPillClass}
              aria-label="Choose model and reasoning effort"
              title="Model and reasoning effort"
              onclick={() => ondetails?.('model')}
            >
              {@render modelPillContent()}
            </button>
          {/if}
          {#if contextUsed !== null}
            <button
              type="button"
              class="ui-press hidden h-8 min-w-0 shrink-0 items-center justify-center rounded-full bg-surface-search transition-colors hover:bg-surface-hover-strong sm:inline-flex"
              aria-label="Open context details"
              onclick={() => ondetails?.('context')}
            >
              <ContextRing used={contextUsed} size={contextSize} />
            </button>
          {/if}
          {#each composerActions as action (action.id)}
            {@const ActionIcon = resolveIcon(action.icon)}
            <button
              type="button"
              class={cn('icon-btn h-10 w-10 max-sm:min-h-10 max-sm:min-w-10 sm:h-8 sm:w-8', action.active?.() && 'bg-surface-2 text-fg-1')}
              aria-label={action.label}
              title={action.label}
              onclick={action.run}
            ><ActionIcon size={16} /></button>
          {/each}
        </div>
        <div class="flex shrink-0 items-center gap-1">
          <input
            bind:this={picker}
            type="file"
            multiple
            hidden
            onchange={(event) => {
              addFiles(Array.from(event.currentTarget.files ?? []));
              event.currentTarget.value = '';
            }}
          />
          {#if transcribeEnabled}
            <Tooltip
              label={recording ? 'Stop recording' : 'Record voice note'}
              shortcut={recording ? 'Esc' : '⌘M'}
              side="top"
              class={cn('icon-btn h-10 w-10 max-sm:min-h-10 max-sm:min-w-10 sm:h-8 sm:w-8 aria-disabled:opacity-40', recording && 'text-status-failed')}
              disabled={disabled || busy}
              onclick={() => void voice.toggle()}
            >
              {#if voice.state === 'transcribing'}<span class="h-4 w-4 animate-spin rounded-full border-2 border-fg-3 border-t-transparent"></span>{:else}<Icon name="mic" size={16} />{/if}
            </Tooltip>
          {/if}
          <Tooltip
            label="Attach file"
            shortcut="⌘U"
            side="top"
            class="icon-btn h-10 w-10 max-sm:min-h-10 max-sm:min-w-10 sm:h-8 sm:w-8 aria-disabled:opacity-40"
            disabled={disabled}
            onclick={() => picker?.click()}
          >
            <Icon name="paperclip" size={16} />
          </Tooltip>
          {#if working}
            <div class="flex" transition:fadeAt>
              <Tooltip
                label="Stop"
                shortcut="Esc"
                side="top"
                class="ui-press inline-flex h-10 w-10 items-center justify-center rounded-full border border-status-failed/30 bg-status-failed/15 text-status-failed transition-colors hover:bg-status-failed/25 pop-in sm:h-8 sm:w-8 aria-disabled:opacity-40"
                disabled={busy}
                onclick={() => void oncancel()}
              >
                <Icon name="square" size={14} />
              </Tooltip>
            </div>
          {/if}
          <Tooltip
            label={action === 'steer' ? 'Steer' : 'Send'}
            shortcut="↵"
            side="top"
            class={cn('ui-press inline-flex h-10 w-10 shrink-0 items-center justify-center gap-1.5 rounded-full bg-brand px-0 font-display text-[12.5px] font-semibold text-brand-fg shadow-[0_8px_22px_-6px_rgba(235,83,36,0.8)] transition-colors group hover:bg-brand-strong sm:h-8 sm:w-auto sm:px-3.5', MOTION_CLASS.press, 'disabled:scale-100 disabled:bg-surface-2 disabled:text-fg-disabled disabled:shadow-none aria-disabled:scale-100 aria-disabled:bg-surface-2 aria-disabled:text-fg-disabled aria-disabled:shadow-none aria-disabled:hover:bg-surface-2')}
            disabled={!canSend}
            onclick={() => void submit()}
          >
            <span class="hidden sm:inline">{action === 'steer' ? 'Steer' : 'Send'}</span>
            <span class="inline-block transition-transform group-active:-translate-y-0.5 motion-reduce:transition-none"><Icon name="arrow-up" size={16} /></span>
          </Tooltip>
        </div>
      </div>
    </div>
  </div>
</div>
