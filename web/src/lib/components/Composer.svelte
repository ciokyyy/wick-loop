<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { expandSlash, resolveComposerAction, shouldSend, slashQuery } from '$lib/composer';
  import { MAX_IMAGES, pickImages, splitAttachments, type ImageAttachment, type RejectReason } from '$lib/images';
  import { api } from '$lib/api';
  import { insertAt, MAX_AUDIO_BYTES, pickAudioType } from '$lib/voice';
  import { collapse, fadeAt, flip, flipAnimation, flipReady, MOTION_CLASS, popPanel, rise, slideDown, staggerDelay } from '$lib/motion';
  import { cn } from '$lib/utils';
  import ContextRing from './ContextRing.svelte';
  import Brand from './Brand.svelte';
  import Icon from './Icon.svelte';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Tooltip from './ui/tooltip.svelte';
  import { formatPluginContextPrefix, type ComposerContextChip } from '$lib/plugins/hostApi';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { resolveIcon, type ActionSlotItem } from '$lib/plugins/types';
  import { Popover, PopoverContent, PopoverTrigger } from '@ui-sdk/svelte/popover';
  import { Command, CommandEmpty, CommandGroup, CommandGroupLabel, CommandInput, CommandItem, CommandList } from '@ui-sdk/svelte/command';
  import Check from '@lucide/svelte/icons/check';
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
    onsubmit: (text: string, files: File[]) => Promise<void> | void;
    oncancel: () => Promise<void> | void;
    modelId?: string;
    models?: Model[];
    onselectmodel?: (input: { model: string; thoughtLevel: string }) => Promise<void> | void;
    seed?: string | null;
  } = $props();

  let text = $state(readDraft());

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
    } catch { errors = ['Draft could not be saved in this browser.']; }
  });
  let attachments = $state<ImageAttachment<File>[]>([]);
  /** Non-image files: no limit, no preview, saved by the daemon instead of sent to the model. */
  let documents = $state<File[]>([]);
  let errors = $state<string[]>([]);
  let busy = $state(false);
  let dragging = $state(false);
  let textarea = $state<HTMLTextAreaElement | null>(null);
  let picker = $state<HTMLInputElement | null>(null);
  let voice = $state<'idle' | 'recording' | 'transcribing' | 'failed'>('idle');
  let voiceError = $state('');
  let audio = $state<Blob | null>(null);
  let elapsed = $state(0);
  let recorder: MediaRecorder | null = null;
  let stream: MediaStream | null = null;
  let chunks: Blob[] = [];
  const recording = $derived(voice === 'recording');
  const clock = $derived(`${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, '0')}`);
  const transcribeEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.transcribe'));

  const action = $derived(resolveComposerAction(working));
  let modelPickerOpen = $state(false);
  let modelSearch = $state('');
  let modelHighlight = $state<string | null>(null);
  let pickerListWrap = $state<HTMLDivElement | null>(null);
  const pickerGroups = $derived(modelGroups(models, modelSearch));
  const pickerActive = $derived(models.find((entry) => entry.id === modelId) ?? models.find((entry) => entry.label === model) ?? null);
  const activeEfforts = $derived(pickerActive?.efforts ?? []);
  const modelPillClass = 'ui-press inline-flex h-10 min-w-0 max-w-[175px] flex-1 items-center gap-1.5 rounded-full border border-white/[0.09] bg-[#191E2D] py-1 pr-2.5 pl-2 text-[12px] text-fg-2 transition-colors hover:bg-[#1F2435] hover:text-fg-1 sm:h-8 sm:max-w-none sm:flex-none';

  $effect(() => {
    if (seed === null) return;
    text = seed;
    seed = null;
    void tick().then(() => textarea?.focus());
  });

  $effect(() => {
    if (!modelPickerOpen) return;
    const key = `${modelId}:${modelSearch}:${pickerGroups.length}`;
    void key;
    const timer = setTimeout(() => {
      const wrap = pickerListWrap;
      const list = wrap?.querySelector<HTMLElement>('[data-testid="composer-model-list"]');
      const active = wrap?.querySelector<HTMLElement>('[data-active="true"]');
      if (!list || !active) return;
      const listRect = list.getBoundingClientRect();
      const activeRect = active.getBoundingClientRect();
      if (activeRect.top >= listRect.top && activeRect.bottom <= listRect.bottom) return;
      list.scrollTop += activeRect.top - listRect.top - (listRect.height - activeRect.height) / 2;
    }, 280);
    return () => clearTimeout(timer);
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

  $effect(() => {
    if (!recording) return;
    let lock: WakeLockSentinel | null = null;
    const request = async () => {
      try { lock = (await navigator.wakeLock?.request('screen')) ?? null; } catch { lock = null; }
    };
    const onVisible = () => { if (document.visibilityState === 'visible' && !lock) void request(); };
    void request();
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      document.removeEventListener('visibilitychange', onVisible);
      void lock?.release().catch(() => {});
    };
  });

  $effect(() => {
    if (voice !== 'recording') return;
    elapsed = 0;
    const timer = setInterval(() => (elapsed += 1), 1000);
    return () => clearInterval(timer);
  });
  const reasonText = (reason: RejectReason) =>
    reason === 'size'
      ? 'is over 10 MB and was not attached.'
      : reason === 'type'
        ? 'is not a PNG, JPEG, WebP or GIF image.'
        : `was not attached (limit ${MAX_IMAGES}).`;

  onDestroy(() => {
    clearAttachments();
    cancelVoice();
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
    const sentChips = contextChips.map((chip) => ({ ...chip }));
    const expanded = expandSlash(text.trim(), known);
    const body = formatPluginContextPrefix(sentChips) + expanded;
    const sent = [...attachments.map((item) => item.file), ...documents];
    text = '';
    clearAttachments();
    errors = [];
    onClearContextChips?.();
    try {
      await onsubmit(body, sent);
    } catch (error) {
      errors = [error instanceof Error ? error.message : String(error)];
      if (sentChips.length > 0) onRestoreContextChips?.(sentChips);
      if (!text && attachments.length === 0 && documents.length === 0) {
        text = draftText;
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

  async function toggleVoice() {
    if (recording) {
      recorder?.stop();
      return;
    }
    if (voice === 'transcribing') return;
    discardVoice();
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const type = pickAudioType((candidate) => MediaRecorder.isTypeSupported(candidate));
      const current = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
      chunks = [];
      current.ondataavailable = (event) => {
        if (event.data.size) chunks.push(event.data);
      };
      current.onstop = () => void finishVoice(current.mimeType);
      current.start();
      recorder = current;
      voice = 'recording';
    } catch (error) {
      releaseMic();
      errors = [error instanceof Error ? error.message : String(error)];
    }
  }

  async function finishVoice(mimeType: string) {
    voice = 'idle';
    releaseMic();
    const blob = new Blob(chunks, { type: mimeType || 'audio/webm' });
    chunks = [];
    if (blob.size > MAX_AUDIO_BYTES) {
      errors = ['Recording is over 25 MB. Record a shorter note.'];
      return;
    }
    await transcribe(blob);
  }

  async function transcribe(blob: Blob) {
    voice = 'transcribing';
    voiceError = '';
    busy = true;
    try {
      const { text: spoken } = await api.transcribe(blob);
      if (!spoken) throw new Error('No speech was recognized.');
      const start = textarea?.selectionStart ?? text.length;
      const end = textarea?.selectionEnd ?? text.length;
      text = insertAt(text, start, end, spoken);
      audio = null;
      voice = 'idle';
    } catch (error) {
      audio = blob;
      voiceError = error instanceof Error ? error.message : String(error);
      voice = 'failed';
    } finally {
      busy = false;
    }
  }

  function discardVoice() {
    audio = null;
    voiceError = '';
    voice = 'idle';
  }

  function releaseMic() {
    stream?.getTracks().forEach((track) => track.stop());
    stream = null;
  }

  function cancelVoice() {
    if (recorder?.state === 'recording') {
      recorder.onstop = null;
      recorder.stop();
    }
    voice = 'idle';
    releaseMic();
  }
</script>

{#snippet modelPillContent()}
  {#if providerIcon}<span class="shrink-0"><Brand id={providerIcon} size={16} /></span>{:else}<Sparkles class="size-3.5 shrink-0 text-[#FF7A3D]" />{/if}
  <span class="min-w-0 truncate">{model || 'Model'}</span>
  {#if effort}<span class="hidden shrink-0 rounded-full bg-[#242A3E] px-1.5 py-px font-mono text-[9.5px] font-medium tracking-[0.04em] text-[#FFB37A] uppercase min-[410px]:inline">{effort}</span>{/if}
{/snippet}

<div class="mx-auto w-full max-w-[820px] px-4 pt-2 pb-[max(1rem,env(safe-area-inset-bottom))]">
  <div class="relative w-full">
    {#if menuOpen}
      <ul
        role="listbox"
        aria-label="Skills"
        class="absolute bottom-full left-0 right-0 z-30 mb-2 max-h-56 overflow-y-auto rounded-2xl border border-white/[0.14] bg-[#131722]/98 p-1.5 text-[13px] shadow-[0_24px_60px_-20px_rgba(0,0,0,0.8)] backdrop-blur-xl"
      >
        {#each hits as hit, index (hit.name)}
          <li role="option" aria-selected={index === menuIndex}>
            <button
              type="button"
              class={cn('flex w-full min-w-0 items-baseline gap-2 rounded-xl px-2.5 py-1.5 text-left', index === menuIndex && 'bg-[#1F2537]')}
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
                class="h-16 w-16 object-cover transition-transform duration-200 group-hover:scale-105 motion-reduce:transition-none"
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
            onclick={() => { text = starter.text; textarea?.focus(); }}>{starter.label}</button>
        {/each}
      </div>
    {/if}
    <div
      class={cn('composer-card relative rounded-2xl border border-white/[0.13] bg-[#121520]/95 p-2.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.08),0_20px_50px_-24px_rgba(0,0,0,0.9)] backdrop-blur-xl transition-[border-color,box-shadow] focus-within:border-[#FF7A3D]/45', dragging && 'border-brand')}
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
      {#if voice !== 'idle'}
        <div class="flex min-w-0 items-center gap-2 px-2 pb-1 pt-2 text-[12px]" role="status" aria-live="polite">
          <span class="relative flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
            {#if voice === 'recording'}<span class="{MOTION_CLASS.radarRing} absolute -inset-1 rounded-full border border-status-failed/50"></span>{/if}
            <span class={cn('h-1.5 w-1.5 rounded-full', voice === 'transcribing' ? 'animate-pulse bg-status-working' : 'bg-status-failed', voice === 'recording' && MOTION_CLASS.radarCore)}></span>
          </span>
          <span class="shrink-0 text-fg-2">
            {#if voice === 'recording'}Recording {clock} · tap the mic to stop
            {:else if voice === 'transcribing'}Transcribing…
            {:else}Transcription failed{/if}
          </span>
          {#if voice === 'failed'}
            <span class="min-w-0 flex-1 truncate text-fg-3">{voiceError}</span>
            <button type="button" class="chip ui-press shrink-0 hover:bg-surface-3" onclick={() => audio && void transcribe(audio)}>Retry</button>
            <button type="button" class="chip ui-press shrink-0 hover:bg-surface-3" onclick={discardVoice}>Discard</button>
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
            <Popover bind:open={modelPickerOpen} onOpenChange={(next) => { if (!next) { modelSearch = ''; modelHighlight = null; } }}>
              <PopoverTrigger class={modelPillClass} aria-label="Choose model and reasoning effort" title="Model and reasoning effort">
                {@render modelPillContent()}
              </PopoverTrigger>
              <PopoverContent
                side="top"
                align="start"
                sideOffset={6}
                collisionPadding={8}
                class="ui-popup w-[min(370px,calc(100vw-2rem))] max-w-[calc(100vw-2rem)] overflow-hidden rounded-2xl border border-white/[0.14] bg-[#131722]/98 p-0 text-fg-1 shadow-[inset_0_1px_0_rgba(255,255,255,0.08),0_30px_70px_-14px_rgba(0,0,0,0.95)] backdrop-blur-2xl"
              >
                <Command bind:value={modelHighlight} bind:query={modelSearch} autoHighlight onAction={(id) => choosePickerModel(id)}>
                  <CommandInput
                    aria-label="Search models"
                    placeholder="Filter models across providers…"
                    class="h-11 w-full border-0 border-b border-white/[0.07] bg-transparent px-3 text-[13px] text-fg-1 outline-none placeholder:text-fg-4"
                  />
                  <CommandEmpty>
                    <p class="px-3 py-4 text-[13px] text-fg-3">No matching models.</p>
                  </CommandEmpty>
                  <div bind:this={pickerListWrap}>
                    <CommandList data-testid="composer-model-list" class="max-h-[min(45dvh,320px)] overflow-y-auto p-1.5">
                    {#each pickerGroups as [heading, items] (heading)}
                      <CommandGroup>
                        <CommandGroupLabel class="px-2 pt-1.5 pb-1 font-mono text-[9.5px] font-semibold tracking-[0.08em] text-[#69708A] uppercase">{heading}</CommandGroupLabel>
                        {#each items as entry (entry.id)}
                          <CommandItem
                            data-active={pickerActive?.id === entry.id ? 'true' : undefined}
                            value={entry.id}
                            label={entry.label}
                            keywords={[entry.id, entry.provider, windowLabel(entry)]}
                            class="flex max-sm:min-h-11 cursor-pointer items-center gap-2.5 rounded-xl border border-transparent px-2.5 py-2 text-[13px] text-fg-1 outline-none data-highlighted:border-[#FF7A3D]/30 data-highlighted:bg-[#1B2030] {pickerActive?.id === entry.id ? 'border-[#FF7A3D]/30 bg-[#1B2030]' : ''}"
                          >
                            <Brand id={modelIconId(entry)} size={16} />
                            <span class="min-w-0 flex-1">
                              <span class="block truncate font-display text-[12.5px] font-medium">{entry.label} · {windowLabel(entry)}{entry.stale ? ' · stale' : ''}</span>
                              {#if priceLabel(entry.cost)}<span class="mt-0.5 inline-flex rounded-md border border-white/[0.06] bg-white/[0.04] px-1.5 py-px font-mono text-[9.5px] text-fg-4">{priceLabel(entry.cost)}</span>{/if}
                            </span>
                            {#if pickerActive?.id === entry.id}<Check class="size-3.5 shrink-0 text-[#FFB37A]" />{/if}
                          </CommandItem>
                        {/each}
                      </CommandGroup>
                    {/each}
                    </CommandList>
                  </div>
                </Command>
                {#if activeEfforts.length > 0}
                  <div class="flex items-center justify-between gap-2 border-t border-white/[0.08] bg-[#0E111A] px-3 py-2.5">
                    <span class="font-mono text-[10.5px] tracking-[0.06em] text-[#7A819A] uppercase">Reasoning</span>
                    <div class="inline-flex rounded-lg bg-[#161A27] p-0.5 font-mono text-[10.5px]" role="group" aria-label="Reasoning effort">
                      {#each activeEfforts as option (option)}
                        <button
                          type="button"
                          aria-pressed={effort === option}
                          class="rounded-md px-2 py-0.5 transition-colors {effort === option ? 'bg-[#FF7A3D]/20 font-semibold text-[#FFB37A]' : 'text-[#7A819A] hover:text-fg-1'}"
                          onclick={() => chooseEffort(option)}
                        >{option}</button>
                      {/each}
                    </div>
                  </div>
                {/if}
              </PopoverContent>
            </Popover>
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
              class="ui-press hidden h-8 min-w-0 shrink-0 items-center justify-center rounded-full bg-[#151926] transition-colors hover:bg-[#1F2435] sm:inline-flex"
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
              class={cn('icon-btn h-10 w-10 max-sm:min-h-10 max-sm:min-w-10 sm:h-8 sm:w-8', recording && 'text-status-failed')}
              disabled={disabled || busy}
              onclick={() => void toggleVoice()}
            >
              {#if voice === 'transcribing'}<span class="h-4 w-4 animate-spin rounded-full border-2 border-fg-3 border-t-transparent"></span>{:else}<Icon name="mic" size={16} />{/if}
            </Tooltip>
          {/if}
          <Tooltip
            label="Attach file"
            shortcut="⌘U"
            side="top"
            class="icon-btn h-10 w-10 max-sm:min-h-10 max-sm:min-w-10 sm:h-8 sm:w-8"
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
                class="ui-press inline-flex h-10 w-10 items-center justify-center rounded-full border border-status-failed/30 bg-status-failed/15 text-status-failed transition-colors hover:bg-status-failed/25 pop-in sm:h-8 sm:w-8"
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
            class={cn('ui-press inline-flex h-10 w-10 shrink-0 items-center justify-center gap-1.5 rounded-full bg-[#FF7A3D] px-0 font-display text-[12.5px] font-semibold text-[#090A0F] shadow-[0_8px_22px_-6px_rgba(255,122,61,0.8)] transition-colors group hover:bg-[#FF8F58] sm:h-8 sm:w-auto sm:px-3.5', MOTION_CLASS.press, 'active:scale-90 disabled:scale-90 disabled:opacity-40 aria-disabled:scale-90 aria-disabled:opacity-40 max-sm:disabled:scale-100 max-sm:aria-disabled:scale-100')}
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
