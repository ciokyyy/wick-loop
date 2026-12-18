<script lang="ts">
  import { onDestroy, setContext, untrack } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Eye from '@lucide/svelte/icons/eye';
  import FileText from '@lucide/svelte/icons/file-text';
  import Image from '@lucide/svelte/icons/image';
  import Mic from '@lucide/svelte/icons/mic';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Wrench from '@lucide/svelte/icons/wrench';
  import { api, sessionFileBase } from '$lib/api';
  import type { IssueDto, IssueSummaryDto } from '$lib/api/types';
  import { pollVisible } from '$lib/buildPoll';
  import { insertIntoComposer } from '$lib/composerInsert.svelte';
  import { MAX_IMAGE_BYTES } from '$lib/images';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { insertAt } from '$lib/voice';
  import { createVoiceInput } from '$lib/voiceInput.svelte';
  import { acceptIssueText, appendGrillAnswers, fixText, previewText } from '$lib/issues';
  import { renderMarkdown } from '$lib/markdown';
  import OpenUIBlock from '$lib/openui/OpenUIBlock.svelte';
  import { ISSUE_CONTEXT } from '$lib/openui/issueContext';
  import { issueLibrary, parseIssueOpenUI } from '$lib/openui/issueLibrary';
  import { splitOpenUIBlocks } from '$lib/openui/parser';
  import ImageMarker from './ImageMarker.svelte';

  let {
    sessionId,
    projectId,
    registerback,
    openEditor = null
  }: {
    sessionId: string;
    projectId: string;
    registerback?: (handler: (() => boolean) | null) => void;
    openEditor?: ((page: string, board: string) => void) | null;
  } = $props();

  let issues = $state<IssueSummaryDto[]>([]);
  let current = $state<IssueDto | null>(null);
  let text = $state('');
  let title = $state('');
  let isNew = $state(false);
  let showDetail = $state(false);
  let preview = $state(false);
  let dirty = $state(false);
  let conflict = $state(false);
  let changedOnDisk = $state(false);
  let errorMessage = $state('');
  let pickedFile = $state<File | null>(null);
  let saving = $state(false);
  let fileInput = $state<HTMLInputElement | null>(null);
  let titleInput = $state<HTMLInputElement | null>(null);
  let textInput = $state<HTMLTextAreaElement | null>(null);
  let voiceTarget = $state<'title' | 'text'>('text');
  const transcribeEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.transcribe'));
  const wickslateEnabled = $derived(pluginStore.loaded ? pluginStore.isEnabled('wickslate') : true);
  setContext(ISSUE_CONTEXT, {
    get projectId() { return projectId; },
    get wickslateEnabled() { return wickslateEnabled; },
    get openEditor() { return openEditor; }
  });
  const voice = createVoiceInput({
    insert: (spoken) => {
      if (voiceTarget === 'title') {
        const start = titleInput?.selectionStart ?? title.length;
        const end = titleInput?.selectionEnd ?? title.length;
        title = insertAt(title, start, end, spoken);
        titleInput?.focus();
      } else {
        const start = textInput?.selectionStart ?? text.length;
        const end = textInput?.selectionEnd ?? text.length;
        text = insertAt(text, start, end, spoken);
        textInput?.focus();
      }
      dirty = true;
    },
    onError: (message) => { errorMessage = message; }
  });
  onDestroy(() => voice.cancel());

  function dictate(target: 'title' | 'text') {
    if (voice.recording && voiceTarget !== target) return;
    voiceTarget = target;
    void voice.toggle();
  }

  const issueFolder = $derived(current?.path ? current.path.replace(/\/issue\.md$/, '') : '');
  const previewSource = $derived(issueFolder ? previewText(text, issueFolder) : text);
  const previewParts = $derived(splitOpenUIBlocks(previewSource));

  function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  function setFailure(error: unknown) {
    const message = messageOf(error);
    errorMessage = message;
    conflict = message.startsWith('409');
  }

  function upsertSummary(issue: IssueDto) {
    const summary: IssueSummaryDto = { id: issue.id, title: issue.title, status: issue.status };
    const index = issues.findIndex((item) => item.id === issue.id);
    issues = index >= 0 ? issues.map((item, i) => (i === index ? summary : item)) : [summary, ...issues];
  }

  function applySaved(issue: IssueDto) {
    current = issue;
    title = issue.title;
    text = issue.text;
    isNew = false;
    showDetail = true;
    dirty = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
    upsertSummary(issue);
  }

  async function load(pid: string): Promise<{ list: IssueSummaryDto[]; detail: IssueDto | null }> {
    const open = untrack(() => current);
    const fetchDetail = Boolean(open && !untrack(() => isNew));
    const [list, detail] = await Promise.all([
      api.issues(pid),
      fetchDetail && open ? api.issue(pid, open.id) : Promise.resolve(null)
    ]);
    return { list, detail };
  }

  function apply(result: { list: IssueSummaryDto[]; detail: IssueDto | null }) {
    issues = result.list;
    const detail = result.detail;
    if (!detail) return;
    const open = untrack(() => current);
    if (!open || open.id !== detail.id) return;
    if (untrack(() => dirty)) {
      if (detail.version !== open.version) changedOnDisk = true;
      return;
    }
    current = detail;
    text = detail.text;
    title = detail.title;
    changedOnDisk = false;
    conflict = false;
    errorMessage = '';
    upsertSummary(detail);
  }

  async function refreshNow() {
    try {
      apply(await load(projectId));
    } catch (error) {
      setFailure(error);
    }
  }

  $effect(() => {
    const pid = projectId;
    const stop = pollVisible(() => load(pid), apply, 5000);
    return stop;
  });

  function confirmDiscard(): boolean {
    return !dirty || window.confirm('Discard unsaved changes?');
  }

  function startNew() {
    if (!confirmDiscard()) return;
    voice.cancel();
    current = null;
    isNew = true;
    showDetail = true;
    preview = false;
    title = '';
    text = '';
    dirty = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
    pickedFile = null;
  }

  function backToList() {
    if (!confirmDiscard()) return;
    voice.cancel();
    showDetail = false;
    current = null;
    isNew = false;
    preview = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
    pickedFile = null;
    dirty = false;
  }

  function handleBack(): boolean {
    if (!showDetail) return false;
    backToList();
    return true;
  }

  $effect(() => {
    if (!registerback) return;
    registerback(handleBack);
    return () => registerback(null);
  });

  async function openIssue(id: string) {
    if (!confirmDiscard()) return;
    voice.cancel();
    errorMessage = '';
    conflict = false;
    changedOnDisk = false;
    try {
      const loaded = await api.issue(projectId, id);
      applySaved(loaded);
      preview = false;
      dirty = false;
    } catch (error) {
      setFailure(error);
    }
  }

  async function saveCurrent(force = false) {
    if (!current || saving) return;
    saving = true;
    errorMessage = '';
    conflict = false;
    try {
      const saved = await api.saveIssue(projectId, current.id, {
        text,
        baseVersion: current.version,
        ...(force ? { force: true } : {})
      });
      applySaved(saved);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  async function save() {
    if (saving) return;
    if (isNew || !current) {
      if (!title.trim()) {
        errorMessage = 'Title is required.';
        return;
      }
      saving = true;
      errorMessage = '';
      try {
        const created = await api.createIssue(projectId, { title: title.trim(), body: text });
        applySaved(created);
      } catch (error) {
        setFailure(error);
      } finally {
        saving = false;
      }
      return;
    }
    await saveCurrent(false);
  }

  async function overwrite() {
    await saveCurrent(true);
  }

  async function acceptIssue() {
    if (!current || saving || current.status !== 'waiting-approval') return;
    const nextText = acceptIssueText(text);
    text = nextText;
    saving = true;
    errorMessage = '';
    conflict = false;
    try {
      const saved = await api.saveIssue(projectId, current.id, {
        text: nextText,
        baseVersion: current.version
      });
      applySaved(saved);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  async function saveGrillAnswers(prompt: string) {
    if (saving) return;
    if (!current || isNew) {
      errorMessage = 'Save the issue before answering.';
      return;
    }
    const nextText = appendGrillAnswers(text, prompt);
    text = nextText;
    dirty = true;
    saving = true;
    errorMessage = '';
    conflict = false;
    try {
      const saved = await api.saveIssue(projectId, current.id, {
        text: nextText,
        baseVersion: current.version
      });
      applySaved(saved);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  function handleOpenUIAction(prompt: string) {
    if (prompt.startsWith('Grill answers:')) return saveGrillAnswers(prompt);
    insertIntoComposer(sessionId, prompt);
    return undefined;
  }

  async function reloadFromDisk() {
    if (!current || saving) return;
    saving = true;
    errorMessage = '';
    try {
      const loaded = await api.issue(projectId, current.id);
      applySaved(loaded);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  async function ensureIssue(): Promise<IssueDto | null> {
    if (current && !isNew) return current;
    if (!title.trim()) {
      errorMessage = 'Title is required.';
      return null;
    }
    const created = await api.createIssue(projectId, { title: title.trim(), body: text });
    applySaved(created);
    return created;
  }

  function toBase64(blob: Blob): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => {
        const value = typeof reader.result === 'string' ? reader.result : '';
        const comma = value.indexOf(',');
        resolve(comma >= 0 ? value.slice(comma + 1) : value);
      };
      reader.onerror = () => reject(reader.error ?? new Error('Could not read image.'));
      reader.readAsDataURL(blob);
    });
  }

  function imageStem(path: string): string {
    const name = path.split('/').pop() ?? path;
    return name.replace(/\.[^.]+$/, '') || name;
  }

  async function onBake(result: {
    name: string;
    bytes: Blob;
    original?: { name: string; file: File };
  }) {
    if (saving) return;
    errorMessage = '';
    if (result.bytes.size > MAX_IMAGE_BYTES || (result.original && result.original.file.size > MAX_IMAGE_BYTES)) {
      errorMessage = 'Image is too large (max 10 MiB).';
      return;
    }
    saving = true;
    try {
      const issue = await ensureIssue();
      if (!issue) return;
      const baseText = current && current.id === issue.id ? text : issue.text;
      const payload = {
        name: result.name,
        imageBase64: await toBase64(result.bytes),
        ...(result.original
          ? { originalName: result.original.name, originalBase64: await toBase64(result.original.file) }
          : {})
      };
      const attached = await api.attachIssueImage(projectId, issue.id, payload);
      pickedFile = null;
      const line = `![${imageStem(attached.path)}](${attached.path})`;
      const nextText = baseText.trim() ? `${baseText.trimEnd()}\n\n${line}\n` : `${line}\n`;
      text = nextText;
      dirty = true;
      try {
        const saved = await api.saveIssue(projectId, issue.id, {
          text: nextText,
          baseVersion: issue.version
        });
        applySaved(saved);
      } catch (error) {
        setFailure(error);
      }
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  function onFileChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) pickedFile = file;
    input.value = '';
  }
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-hidden bg-[#0B0D14] text-fg-1">
  {#if !showDetail}
    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3 sm:px-4">
      <div class="mx-auto flex max-w-[760px] flex-col gap-3">
        <header class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-center gap-2.5">
            <span class="grid size-9 shrink-0 place-items-center rounded-xl border border-[#FF7A3D]/25 bg-[#FF7A3D]/10 text-[#FFB37A]">
              <FileText class="size-[17px]" />
            </span>
            <div class="min-w-0">
              <h2 class="truncate font-display text-[16px] font-semibold tracking-[-0.01em]">Issues</h2>
              <p class="font-mono text-[9.5px] tracking-[0.1em] text-[#7A819A] uppercase">
                {issues.length} {issues.length === 1 ? 'issue' : 'issues'}
              </p>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-[#10131C] px-2.5 text-[12px] font-medium text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1 max-sm:min-h-11"
              onclick={refreshNow}
            >
              <RefreshCw class="size-3.5" />
              Refresh
            </button>
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl bg-[#FF7A3D] px-3 font-display text-[12px] font-semibold text-[#090A0F] shadow-[0_8px_20px_-10px_rgba(255,122,61,0.9)] transition-colors hover:bg-[#FF8F58] max-sm:min-h-11"
              onclick={startNew}
            >
              <Plus class="size-4" />
              New
            </button>
          </div>
        </header>

        {#if errorMessage}
          <div class="flex items-start gap-2 rounded-2xl border border-status-failed/35 bg-status-failed/10 px-3 py-2.5 text-[12.5px] text-failed-fg" role="alert">
            <TriangleAlert class="mt-0.5 size-4 shrink-0" />
            <span class="min-w-0">{errorMessage}</span>
          </div>
        {/if}

        {#if issues.length === 0}
          <div class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-[#11141D]/60 px-4 py-10 text-center" role="status">
            <span class="grid size-10 place-items-center rounded-2xl bg-[#161A27] text-[#7A819A]">
              <FileText class="size-5" />
            </span>
            <p class="font-display text-[13px] font-medium text-fg-2">No issues yet</p>
            <p class="max-w-[280px] text-[11.5px] leading-relaxed text-[#8D94AD]">File a bug with New. Attach a screenshot and draw on it if it helps.</p>
          </div>
        {:else}
          <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-[#11141D] shadow-card">
            {#each issues as item (item.id)}
              <button
                type="button"
                class="ui-press group flex w-full items-center gap-3 border-b border-white/[0.06] px-3 py-2.5 text-left transition-colors last:border-b-0 hover:bg-[#181D2B] max-sm:min-h-11"
                onclick={() => openIssue(item.id)}
              >
                <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-white/[0.06] bg-[#161A27] font-mono text-[11px] text-[#FFB37A]">
                  {item.id.split('-')[0]}
                </span>
                <span class="min-w-0 flex-1">
                  <span class="block truncate font-display text-[13px] font-medium text-fg-1">{item.title}</span>
                  <span class="mt-0.5 block truncate font-mono text-[10px] text-[#7A819A]">.wick/issues/{item.id}</span>
                </span>
                <ChevronRight class="size-3.5 shrink-0 text-[#6F7690] transition-colors group-hover:text-[#FFB37A]" />
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {:else}
    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3 sm:px-4">
      <div class="mx-auto flex max-w-[820px] flex-col gap-3">
        <header class="flex flex-wrap items-start justify-between gap-3">
          <div class="min-w-0 flex-1">
            <p class="font-mono text-[9.5px] tracking-[0.1em] text-[#7A819A] uppercase">
              {isNew ? 'New issue' : current ? `Issue ${current.id.split('-')[0]}` : 'Issue'}
            </p>
            <h2 class="mt-0.5 truncate font-display text-[18px] font-semibold tracking-[-0.01em]">
              {isNew ? 'New issue' : current?.title ?? 'Issue'}
            </h2>
            {#if current && !isNew}
              <p class="mt-0.5 truncate font-mono text-[10px] text-[#6F7690]">{current.path}</p>
            {/if}
          </div>
          <div class="flex shrink-0 items-center gap-1 rounded-xl border border-white/[0.08] bg-[#0E1119] p-1" role="group" aria-label="Issue view">
            <button
              type="button"
              class="ui-press inline-flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12px] font-medium transition-colors {!preview ? 'bg-[#1A1F2E] text-fg-1 shadow-sm' : 'text-[#8D94AD] hover:text-fg-1'}"
              aria-pressed={!preview}
              onclick={() => { voice.cancel(); preview = false; }}
            >
              <Pencil class="size-3.5" />
              Edit
            </button>
            <button
              type="button"
              class="ui-press inline-flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12px] font-medium transition-colors {preview ? 'bg-[#1A1F2E] text-fg-1 shadow-sm' : 'text-[#8D94AD] hover:text-fg-1'}"
              aria-pressed={preview}
              onclick={() => { voice.cancel(); preview = true; }}
            >
              <Eye class="size-3.5" />
              Preview
            </button>
          </div>
        </header>

        <div class="flex flex-wrap items-center gap-1.5 rounded-2xl border border-white/[0.07] bg-[#0E1119] p-1.5">
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-[#10131C] px-2.5 text-[12px] font-medium text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1 max-sm:min-h-11"
            onclick={refreshNow}
          >
            <RefreshCw class="size-3.5" />
            Refresh
          </button>
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-[#10131C] px-2.5 text-[12px] font-medium text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-50 max-sm:min-h-11"
            disabled={!current || saving}
            onclick={() => {
              if (!saving && current) insertIntoComposer(sessionId, fixText(current.path));
            }}
          >
            <Wrench class="size-3.5" />
            Fix
          </button>
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-[#10131C] px-2.5 text-[12px] font-medium text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-50 max-sm:min-h-11"
            disabled={saving}
            onclick={() => fileInput?.click()}
          >
            <Image class="size-3.5" />
            Attach image
          </button>
          <input
            bind:this={fileInput}
            type="file"
            accept="image/*"
            class="hidden"
            aria-label="Choose image"
            onchange={onFileChange}
          />
          <span class="min-w-0 flex-1"></span>
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl bg-[#FF7A3D] px-3 font-display text-[12px] font-semibold text-[#090A0F] shadow-[0_8px_20px_-10px_rgba(255,122,61,0.9)] transition-colors hover:bg-[#FF8F58] disabled:opacity-50 max-sm:min-h-11"
            disabled={saving}
            onclick={save}
          >
            <Check class="size-3.5" />
            Save
          </button>
          {#if current && !isNew && current.status === 'waiting-approval'}
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-[#3ECF8E]/30 bg-[#3ECF8E]/10 px-3 font-display text-[12px] font-semibold text-[#5CE0A4] transition-colors hover:bg-[#3ECF8E]/15 disabled:opacity-50 max-sm:min-h-11"
              disabled={saving}
              onclick={acceptIssue}
            >
              <Check class="size-3.5" />
              Accept
            </button>
          {/if}
        </div>

        {#if errorMessage}
          <div class="flex items-start gap-2 rounded-2xl border border-status-failed/35 bg-status-failed/10 px-3 py-2.5 text-[12.5px] text-failed-fg" role="alert">
            <TriangleAlert class="mt-0.5 size-4 shrink-0" />
            <span class="min-w-0">{errorMessage}</span>
          </div>
        {/if}
        {#if conflict}
          <div class="flex flex-wrap items-center gap-2 rounded-2xl border border-status-failed/35 bg-status-failed/10 p-3 text-[12.5px] text-failed-fg">
            <button
              type="button"
              class="ui-press inline-flex min-h-9 items-center rounded-xl border border-white/20 bg-[#0F121B] px-3 text-[12px] text-fg-2 max-sm:min-h-11 disabled:opacity-50"
              disabled={saving}
              onclick={reloadFromDisk}
            >
              Reload (discard mine)
            </button>
            <button
              type="button"
              class="ui-press inline-flex min-h-9 items-center rounded-xl bg-[#FF7A3D] px-3 font-display text-[12px] font-semibold text-[#090A0F] max-sm:min-h-11 disabled:opacity-50"
              disabled={saving}
              onclick={overwrite}
            >
              Overwrite with mine
            </button>
          </div>
        {/if}
        {#if changedOnDisk}
          <p class="flex items-start gap-2 rounded-2xl border border-[#F59E0B]/30 bg-[#F59E0B]/10 px-3 py-2.5 text-[12.5px] text-[#FBBF24]" role="status">
            <TriangleAlert class="mt-0.5 size-4 shrink-0" />
            <span class="min-w-0">Changed on disk</span>
          </p>
        {/if}

        {#if pickedFile}
          <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-[#11141D] p-3 shadow-card">
            <ImageMarker
              file={pickedFile}
              onbake={onBake}
              oncancel={() => (pickedFile = null)}
            />
          </div>
        {/if}

        {#if preview}
          <div class="min-w-0 rounded-2xl border border-white/[0.08] bg-[#11141D] p-4 text-[13px] shadow-card sm:p-5" data-testid="issue-preview">
            <div class="flex min-w-0 flex-col gap-4">
              {#each previewParts as part, index (index)}
                {#if part.kind === 'markdown'}
                  <article class="md min-w-0">{@html renderMarkdown(part.text, sessionFileBase(sessionId))}</article>
                {:else}
                  <div class="min-w-0">
                    <OpenUIBlock
                      source={part.source}
                      closed={part.closed}
                      onaction={handleOpenUIAction}
                      library={issueLibrary}
                      parse={parseIssueOpenUI}
                    />
                  </div>
                {/if}
              {/each}
            </div>
          </div>
        {:else}
          <div class="flex flex-col gap-3 rounded-2xl border border-white/[0.08] bg-[#11141D] p-3 shadow-card sm:p-4">
            {#if voice.state !== 'idle'}
              <div class="flex min-w-0 flex-wrap items-center gap-2 rounded-xl border border-white/[0.08] bg-[#0B0D14] px-2.5 py-2 text-[12px]" role="status" aria-live="polite">
                <span class="relative flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
                  {#if voice.recording}<span class="absolute -inset-1 animate-ping rounded-full border border-[#FF7A3D]/40"></span>{/if}
                  <span class="h-1.5 w-1.5 rounded-full {voice.state === 'transcribing' ? 'animate-pulse bg-[#FF7A3D]' : voice.recording ? 'bg-[#FF7A3D]' : 'bg-status-failed'}"></span>
                </span>
                <span class="shrink-0 text-[#B5BBD0]">
                  {#if voice.recording}Recording {voice.clock} · tap the mic to stop
                  {:else if voice.state === 'transcribing'}Transcribing…
                  {:else}Transcription failed{/if}
                </span>
                {#if voice.state === 'failed'}
                  <span class="min-w-0 flex-1 truncate text-[#8D94AD]">{voice.error}</span>
                  <button
                    type="button"
                    class="ui-press shrink-0 rounded-lg border border-white/[0.08] bg-[#161A27] px-2 py-0.5 text-[11px] text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1"
                    onclick={() => void voice.retry()}
                  >
                    Retry
                  </button>
                  <button
                    type="button"
                    class="ui-press shrink-0 rounded-lg border border-white/[0.08] bg-[#161A27] px-2 py-0.5 text-[11px] text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1"
                    onclick={voice.discard}
                  >
                    Discard
                  </button>
                {/if}
              </div>
            {/if}
            {#if isNew}
              <div class="flex flex-col gap-1.5">
                <div class="flex min-h-7 items-center justify-between gap-2">
                  <span class="font-mono text-[9.5px] tracking-[0.1em] text-[#7A819A] uppercase">Title</span>
                  {#if transcribeEnabled}
                    <button
                      type="button"
                      class="ui-press grid size-7 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-[#161A27] text-[#8D94AD] transition-colors hover:border-[#FF7A3D]/35 hover:text-[#FFB37A] disabled:opacity-50 max-sm:size-9 {voice.recording && voiceTarget === 'title' ? 'border-[#FF7A3D]/40 bg-[#FF7A3D]/15 text-[#FFB37A]' : ''}"
                      aria-label={voice.recording && voiceTarget === 'title' ? 'Stop recording' : 'Dictate issue title'}
                      title={voice.recording && voiceTarget === 'title' ? 'Stop recording' : 'Dictate issue title'}
                      disabled={voice.state === 'transcribing' || (voice.recording && voiceTarget !== 'title')}
                      onclick={() => dictate('title')}
                    >
                      {#if voice.state === 'transcribing' && voiceTarget === 'title'}
                        <span class="size-3.5 animate-spin rounded-full border-2 border-[#8D94AD] border-t-transparent"></span>
                      {:else}
                        <Mic class="size-3.5" />
                      {/if}
                    </button>
                  {/if}
                </div>
                <input
                  bind:this={titleInput}
                  type="text"
                  aria-label="Issue title"
                  placeholder="Short summary"
                  class="w-full rounded-xl border border-white/[0.08] bg-[#0B0D14] px-3 py-2.5 font-display text-base text-fg outline-none transition-colors placeholder:text-[#6F7690] focus:border-[#FF7A3D]/50 sm:text-[13px]"
                  bind:value={title}
                  oninput={() => (dirty = true)}
                />
              </div>
            {/if}
            <div class="flex flex-col gap-1.5">
              <div class="flex min-h-7 items-center justify-between gap-2">
                <span class="font-mono text-[9.5px] tracking-[0.1em] text-[#7A819A] uppercase">Description · Markdown</span>
                {#if transcribeEnabled}
                  <button
                    type="button"
                    class="ui-press grid size-7 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-[#161A27] text-[#8D94AD] transition-colors hover:border-[#FF7A3D]/35 hover:text-[#FFB37A] disabled:opacity-50 max-sm:size-9 {voice.recording && voiceTarget === 'text' ? 'border-[#FF7A3D]/40 bg-[#FF7A3D]/15 text-[#FFB37A]' : ''}"
                    aria-label={voice.recording && voiceTarget === 'text' ? 'Stop recording' : 'Dictate issue description'}
                    title={voice.recording && voiceTarget === 'text' ? 'Stop recording' : 'Dictate issue description'}
                    disabled={voice.state === 'transcribing' || (voice.recording && voiceTarget !== 'text')}
                    onclick={() => dictate('text')}
                  >
                    {#if voice.state === 'transcribing' && voiceTarget === 'text'}
                      <span class="size-3.5 animate-spin rounded-full border-2 border-[#8D94AD] border-t-transparent"></span>
                    {:else}
                      <Mic class="size-3.5" />
                    {/if}
                  </button>
                {/if}
              </div>
              <textarea
                bind:this={textInput}
                aria-label="Issue text"
                class="min-h-[320px] w-full resize-y rounded-xl border border-white/[0.08] bg-[#0B0D14] px-3 py-2.5 font-mono text-base leading-6 text-fg outline-none transition-colors focus:border-[#FF7A3D]/50 sm:text-[13px]"
                bind:value={text}
                oninput={() => (dirty = true)}
              ></textarea>
            </div>
            {#if changedOnDisk}
              <p class="text-[11.5px] text-[#8D94AD]">Saving writes your text over the disk version.</p>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>
