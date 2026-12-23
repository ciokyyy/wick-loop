<script lang="ts">
  import { onDestroy, onMount, setContext, untrack } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import FileText from '@lucide/svelte/icons/file-text';
  import Mic from '@lucide/svelte/icons/mic';
  import Plus from '@lucide/svelte/icons/plus';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Wrench from '@lucide/svelte/icons/wrench';
  import { api, sessionFileBase } from '$lib/api';
  import type { CreateDocRequest, DocDto, DocSummaryDto } from '$lib/api/types';
  import { pollVisible } from '$lib/buildPoll';
  import { insertIntoComposer } from '$lib/composerInsert.svelte';
  import { toPromptFile } from '$lib/images';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { insertAt } from '$lib/voice';
  import { createVoiceInput } from '$lib/voiceInput.svelte';
  import { acceptDocText, appendGrillAnswers, fixText, groupDocs, hasGrillAnswers, joinFront, normalizeStatus, previewText, splitFront } from '$lib/docs';
  import { ISSUE_CONTEXT } from '$lib/openui/issueContext';
  import type { OpenUIActionResult } from '$lib/openui/ActionBar.svelte';
  import DocStatusBadge from './DocStatusBadge.svelte';

  type DocTemplate = 'decisions' | 'design' | 'issue' | 'adr' | 'guide';

  const TEMPLATES: { value: DocTemplate; label: string }[] = [
    { value: 'decisions', label: 'Decisions' },
    { value: 'design', label: 'Design' },
    { value: 'issue', label: 'Issue' },
    { value: 'adr', label: 'ADR' },
    { value: 'guide', label: 'Guide' }
  ];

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

  let docs = $state<DocSummaryDto[]>([]);
  let current = $state<DocDto | null>(null);
  let text = $state('');
  let title = $state('');
  let template = $state<DocTemplate>('issue');
  let specSlug = $state('');
  let isNew = $state(false);
  let showDetail = $state(false);
  let sourceMode = $state(false);
  let dirty = $state(false);
  let conflict = $state(false);
  let changedOnDisk = $state(false);
  let errorMessage = $state('');
  let saving = $state(false);
  let titleInput = $state<HTMLInputElement | null>(null);
  let textInput = $state<HTMLTextAreaElement | null>(null);
  let editorWrap = $state<HTMLDivElement | null>(null);
  let editorRef = $state<{ insertText(text: string): void } | null>(null);
  let EditorComponent = $state<typeof import('./DocEditor.svelte')['default'] | null>(null);
  let voiceTarget = $state<'title' | 'text'>('text');
  let uploadSaveChain: Promise<void> = Promise.resolve();
  let pendingUploadSaves = 0;
  let activeSave: Promise<void> | null = null;
  const transcribeEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.transcribe'));
  const wickslateEnabled = $derived(pluginStore.loaded ? pluginStore.isEnabled('wickslate') : true);
  const usesSpec = $derived(template === 'decisions' || template === 'design' || template === 'issue');
  const docContext = {
    get projectId() { return projectId; },
    get wickslateEnabled() { return wickslateEnabled; },
    get openEditor() { return openEditor; },
    get grillAnswered() { return (grillTitle: string, count: number) => hasGrillAnswers(current?.text ?? '', grillTitle, count); }
  };
  const docContextMap = new Map([[ISSUE_CONTEXT, docContext]]);
  setContext(ISSUE_CONTEXT, docContext);
  const voice = createVoiceInput({
    insert: (spoken) => {
      if (voiceTarget === 'title') {
        const start = titleInput?.selectionStart ?? title.length;
        const end = titleInput?.selectionEnd ?? title.length;
        title = insertAt(title, start, end, spoken);
        titleInput?.focus();
      } else if (sourceMode) {
        const start = textInput?.selectionStart ?? text.length;
        const end = textInput?.selectionEnd ?? text.length;
        text = insertAt(text, start, end, spoken);
        textInput?.focus();
      } else {
        editorRef?.insertText(spoken);
        editorWrap?.querySelector<HTMLElement>('.ProseMirror')?.focus();
      }
      dirty = true;
    },
    onError: (message) => { errorMessage = message; }
  });
  onDestroy(() => voice.cancel());
  onMount(() => {
    let cancelled = false;
    void import('./DocEditor.svelte').then((module) => {
      if (!cancelled) EditorComponent = module.default;
    });
    return () => {
      cancelled = true;
    };
  });

  function dictate(target: 'title' | 'text') {
    if (voice.recording && voiceTarget !== target) return;
    voiceTarget = target;
    void voice.toggle();
  }

  function toggleSource() {
    voice.cancel();
    sourceMode = !sourceMode;
  }

  const docFolder = $derived(current?.path && current.path.includes('/') ? current.path.replace(/\/[^/]+$/, '') : '');
  const editorBody = $derived(splitFront(text).body);
  const grouped = $derived(groupDocs(docs));
  const sections = $derived(
    [
      { key: 'issues', title: 'Issues', docs: grouped.issues },
      { key: 'adrs', title: 'ADRs', docs: grouped.adrs },
      { key: 'guides', title: 'Guides', docs: grouped.guides },
      { key: 'repo', title: 'Repo Docs', docs: grouped.repo }
    ].filter((section) => section.docs.length > 0)
  );
  const resolveSrc = $derived.by(() => {
    const folder = docFolder;
    const fileBase = sessionFileBase(sessionId);
    return (path: string) => {
      if (!folder) return path;
      const rewritten = previewText(`![image](${path})`, folder);
      const prefix = '![image](file://';
      if (!rewritten.startsWith(prefix) || !rewritten.endsWith(')')) return path;
      return `${fileBase}?path=${rewritten.slice(prefix.length, -1)}`;
    };
  });

  function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  function setFailure(error: unknown) {
    const message = messageOf(error);
    errorMessage = message;
    conflict = message.startsWith('409');
  }

  function upsertSummary(doc: DocDto) {
    const index = docs.findIndex((item) => item.path === doc.path);
    const previous = index >= 0 ? docs[index] : null;
    const summary: DocSummaryDto = {
      path: doc.path,
      title: doc.title,
      kind: doc.kind,
      status: doc.status,
      resolution: doc.resolution ?? null,
      spec: doc.spec ?? null,
      local: doc.local,
      trackingManaged: doc.trackingManaged,
      ignored: previous?.ignored ?? false,
      ...(previous?.ignoreHit ? { ignoreHit: previous.ignoreHit } : {})
    };
    docs = index >= 0 ? docs.map((item, i) => (i === index ? summary : item)) : [summary, ...docs];
  }

  function applySaved(doc: DocDto) {
    current = doc;
    title = doc.title;
    text = doc.text;
    isNew = false;
    showDetail = true;
    dirty = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
    upsertSummary(doc);
  }

  async function load(pid: string): Promise<{ list: DocSummaryDto[]; detail: DocDto | null }> {
    const open = untrack(() => current);
    const fetchDetail = Boolean(open && !untrack(() => isNew));
    const [list, detail] = await Promise.all([
      api.docs(pid),
      fetchDetail && open ? api.doc(pid, open.path) : Promise.resolve(null)
    ]);
    return { list, detail };
  }

  function apply(result: { list: DocSummaryDto[]; detail: DocDto | null }) {
    docs = result.list;
    const detail = result.detail;
    if (!detail) return;
    const open = untrack(() => current);
    if (!open || open.path !== detail.path) return;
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
    pendingUploadSaves = 0;
    current = null;
    isNew = true;
    showDetail = true;
    sourceMode = false;
    template = 'issue';
    specSlug = '';
    title = '';
    text = '';
    dirty = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
  }

  function backToList() {
    if (!confirmDiscard()) return;
    voice.cancel();
    pendingUploadSaves = 0;
    showDetail = false;
    current = null;
    isNew = false;
    sourceMode = false;
    conflict = false;
    changedOnDisk = false;
    errorMessage = '';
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

  async function openDoc(path: string) {
    if (!confirmDiscard()) return;
    voice.cancel();
    pendingUploadSaves = 0;
    errorMessage = '';
    conflict = false;
    changedOnDisk = false;
    try {
      const loaded = await api.doc(projectId, path);
      applySaved(loaded);
      sourceMode = false;
      dirty = false;
    } catch (error) {
      setFailure(error);
    }
  }

  async function saveCurrent(force = false) {
    if (activeSave) await activeSave;
    if (!current || saving) return;
    const doc = current;
    const sentText = text;
    const run = (async () => {
      saving = true;
      errorMessage = '';
      conflict = false;
      try {
        const saved = await api.saveDoc(projectId, {
          path: doc.path,
          text: sentText,
          baseVersion: doc.version,
          ...(force ? { force: true } : {})
        });
        if (text === sentText) {
          applySaved(saved);
        } else {
          current = { ...saved, text };
          dirty = true;
          conflict = false;
          changedOnDisk = false;
          errorMessage = '';
          upsertSummary(saved);
        }
      } catch (error) {
        setFailure(error);
      } finally {
        saving = false;
      }
    })();
    activeSave = run;
    try {
      await run;
    } finally {
      if (activeSave === run) activeSave = null;
    }
  }

  function createPayload(): CreateDocRequest {
    const payload: CreateDocRequest = { template, title: title.trim() };
    if (usesSpec && specSlug.trim()) payload.spec = specSlug.trim();
    if (text) payload.body = text;
    return payload;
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
        const created = await api.createDoc(projectId, createPayload());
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

  async function acceptDoc() {
    if (!current || saving) return;
    if (normalizeStatus(current.status, current.resolution).status !== 'in-progress') return;
    const nextText = acceptDocText(text);
    text = nextText;
    saving = true;
    errorMessage = '';
    conflict = false;
    try {
      const saved = await api.saveDoc(projectId, {
        path: current.path,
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

  async function saveGrillAnswers(prompt: string): Promise<OpenUIActionResult> {
    if (saving) return { ok: false, message: 'Another save is still in progress.' };
    if (!current || isNew) {
      errorMessage = 'Save the doc before answering.';
      return { ok: false, message: errorMessage };
    }
    await uploadSaveChain;
    if (saving) return { ok: false, message: 'Another save is still in progress.' };
    if (!current || isNew) {
      errorMessage = 'Save the doc before answering.';
      return { ok: false, message: errorMessage };
    }
    const nextText = appendGrillAnswers(text, prompt);
    text = nextText;
    dirty = true;
    saving = true;
    errorMessage = '';
    conflict = false;
    try {
      const saved = await api.saveDoc(projectId, {
        path: current.path,
        text: nextText,
        baseVersion: current.version
      });
      applySaved(saved);
      return { ok: true };
    } catch (error) {
      setFailure(error);
      return { ok: false, message: errorMessage };
    } finally {
      saving = false;
    }
  }

  function handleOpenUIAction(prompt: string): Promise<OpenUIActionResult> | undefined {
    if (prompt.startsWith('Grill answers:')) return saveGrillAnswers(prompt);
    insertIntoComposer(sessionId, prompt);
    return undefined;
  }

  async function reloadFromDisk() {
    if (!current || saving) return;
    saving = true;
    errorMessage = '';
    try {
      const loaded = await api.doc(projectId, current.path);
      applySaved(loaded);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  async function ensureDoc(): Promise<DocDto | null> {
    if (current && !isNew) return current;
    if (!title.trim()) return null;
    const created = await api.createDoc(projectId, createPayload());
    applySaved(created);
    return created;
  }

  async function upload(file: File): Promise<string> {
    await uploadSaveChain;
    errorMessage = '';
    const doc = await ensureDoc();
    if (!doc) throw new Error('Add a title first');
    const { name, dataBase64 } = await toPromptFile(file);
    const attached = await api.attachDocImage(projectId, { path: doc.path, name, imageBase64: dataBase64 });
    pendingUploadSaves += 1;
    return attached.path;
  }

  function handleBodyChange(body: string) {
    const { front } = splitFront(text);
    text = joinFront(front, body);
    dirty = true;
    if (pendingUploadSaves > 0) {
      pendingUploadSaves -= 1;
      uploadSaveChain = uploadSaveChain.then(() => saveCurrent(false));
    }
  }
</script>

{#snippet docRow(item: DocSummaryDto)}
  <button
    type="button"
    class="ui-press group flex w-full items-center gap-3 border-b border-white/[0.06] px-3 py-2.5 text-left transition-colors last:border-b-0 hover:bg-surface-hover max-sm:min-h-11"
    onclick={() => openDoc(item.path)}
  >
    <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-white/[0.06] bg-surface-2 text-fg-soft">
      <FileText class="size-4" />
    </span>
    <span class="min-w-0 flex-1">
      <span class="flex min-w-0 flex-wrap items-center gap-2">
        <span class="min-w-0 truncate font-display text-[13px] font-medium text-fg-1">{item.title}</span>
        <DocStatusBadge status={item.status} resolution={item.resolution} />
      </span>
      <span class="mt-0.5 block truncate font-mono text-[10px] text-fg-soft">{item.path}</span>
    </span>
    <ChevronRight class="size-3.5 shrink-0 text-fg-subtle transition-colors group-hover:text-accent-local-fg" />
  </button>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col overflow-hidden bg-sidebar text-fg-1">
  {#if !showDetail}
    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3 sm:px-4">
      <div class="mx-auto flex max-w-[760px] flex-col gap-3">
        <header class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-center gap-2.5">
            <span class="grid size-9 shrink-0 place-items-center rounded-xl border border-brand/25 bg-brand/10 text-accent-local-fg">
              <FileText class="size-[17px]" />
            </span>
            <div class="min-w-0">
              <h2 class="truncate font-display text-[16px] font-semibold tracking-[-0.01em]">Docs</h2>
              <p class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">
                {docs.length} {docs.length === 1 ? 'doc' : 'docs'}
              </p>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-surface-control px-2.5 text-[12px] font-medium text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1 max-sm:min-h-11"
              onclick={refreshNow}
            >
              <RefreshCw class="size-3.5" />
              Refresh
            </button>
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl bg-brand px-3 font-display text-[12px] font-semibold text-brand-fg shadow-[0_8px_20px_-10px_rgba(235,83,36,0.9)] transition-colors hover:bg-brand-strong max-sm:min-h-11"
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

        {#if docs.length === 0}
          <div class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-surface-card/60 px-4 py-10 text-center" role="status">
            <span class="grid size-10 place-items-center rounded-2xl bg-surface-2 text-fg-soft">
              <FileText class="size-5" />
            </span>
            <p class="font-display text-[13px] font-medium text-fg-2">No docs yet</p>
            <p class="max-w-[280px] text-[11.5px] leading-relaxed text-fg-4">Create a decision, design, issue, ADR, or guide with New.</p>
          </div>
        {:else}
          {#if grouped.specs.length > 0}
            <section class="flex flex-col gap-2" aria-label="Specs">
              <h3 class="font-mono text-[10px] tracking-[0.12em] text-fg-soft uppercase">Specs</h3>
              {#each grouped.specs as group (group.spec)}
                <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-surface-card shadow-card">
                  <div class="flex items-center justify-between gap-2 border-b border-white/[0.06] bg-surface-sunken px-3 py-2">
                    <span class="truncate font-mono text-[11px] font-medium text-accent-local-fg">{group.spec}</span>
                    <span class="font-mono text-[10px] text-fg-soft">{group.docs.length}</span>
                  </div>
                  {#each group.docs as item (item.path)}
                    {@render docRow(item)}
                  {/each}
                </div>
              {/each}
            </section>
          {/if}
          {#each sections as section (section.key)}
            <section class="flex flex-col gap-2" aria-label={section.title}>
              <h3 class="font-mono text-[10px] tracking-[0.12em] text-fg-soft uppercase">{section.title}</h3>
              <div class="overflow-hidden rounded-2xl border border-white/[0.08] bg-surface-card shadow-card">
                {#each section.docs as item (item.path)}
                  {@render docRow(item)}
                {/each}
              </div>
            </section>
          {/each}
        {/if}
      </div>
    </div>
  {:else}
    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-3 sm:px-4">
      <div class="mx-auto flex max-w-[820px] flex-col gap-3">
        <header class="flex flex-wrap items-start justify-between gap-3">
          <div class="min-w-0 flex-1">
            <p class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">
              {isNew ? 'New doc' : current ? current.kind : 'Doc'}
            </p>
            <div class="mt-0.5 flex min-w-0 flex-wrap items-center gap-2">
              <h2 class="truncate font-display text-[18px] font-semibold tracking-[-0.01em]">
                {isNew ? 'New doc' : current?.title ?? 'Doc'}
              </h2>
              {#if current && !isNew}
                <DocStatusBadge status={current.status} resolution={current.resolution} />
              {/if}
            </div>
            {#if current && !isNew}
              <p class="mt-0.5 truncate font-mono text-[10px] text-fg-subtle">{current.path}</p>
            {/if}
          </div>
          <button
            type="button"
            class="ui-press inline-flex h-8 shrink-0 items-center gap-1.5 rounded-xl border border-white/[0.08] px-2.5 text-[12px] font-medium transition-colors max-sm:min-h-11 {sourceMode ? 'bg-surface-tab-active text-fg-1 shadow-sm' : 'bg-surface-sunken text-fg-4 hover:text-fg-1'}"
            aria-pressed={sourceMode}
            onclick={toggleSource}
          >
            Source
          </button>
        </header>

        <div class="flex flex-wrap items-center gap-1.5 rounded-2xl border border-white/[0.07] bg-surface-sunken p-1.5">
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-surface-control px-2.5 text-[12px] font-medium text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1 max-sm:min-h-11"
            onclick={refreshNow}
          >
            <RefreshCw class="size-3.5" />
            Refresh
          </button>
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-surface-control px-2.5 text-[12px] font-medium text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-50 max-sm:min-h-11"
            disabled={!current || saving}
            onclick={() => {
              if (!saving && current) insertIntoComposer(sessionId, fixText(current.path));
            }}
          >
            <Wrench class="size-3.5" />
            Fix
          </button>
          <span class="min-w-0 flex-1"></span>
          <button
            type="button"
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl bg-brand px-3 font-display text-[12px] font-semibold text-brand-fg shadow-[0_8px_20px_-10px_rgba(235,83,36,0.9)] transition-colors hover:bg-brand-strong disabled:opacity-50 max-sm:min-h-11"
            disabled={saving}
            onclick={save}
          >
            <Check class="size-3.5" />
            Save
          </button>
          {#if current && !isNew && normalizeStatus(current.status, current.resolution).status === 'in-progress'}
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl border border-status-done/30 bg-status-done/10 px-3 font-display text-[12px] font-semibold text-status-done-fg transition-colors hover:bg-status-done/15 disabled:opacity-50 max-sm:min-h-11"
              disabled={saving}
              onclick={acceptDoc}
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
              class="ui-press inline-flex min-h-9 items-center rounded-xl border border-white/20 bg-surface-1 px-3 text-[12px] text-fg-2 max-sm:min-h-11 disabled:opacity-50"
              disabled={saving}
              onclick={reloadFromDisk}
            >
              Reload (discard mine)
            </button>
            <button
              type="button"
              class="ui-press inline-flex min-h-9 items-center rounded-xl bg-brand px-3 font-display text-[12px] font-semibold text-brand-fg max-sm:min-h-11 disabled:opacity-50"
              disabled={saving}
              onclick={overwrite}
            >
              Overwrite with mine
            </button>
          </div>
        {/if}
        {#if changedOnDisk}
          <p class="flex items-start gap-2 rounded-2xl border border-status-warn/30 bg-status-warn/10 px-3 py-2.5 text-[12.5px] text-status-warn-strong" role="status">
            <TriangleAlert class="mt-0.5 size-4 shrink-0" />
            <span class="min-w-0">Changed on disk</span>
          </p>
        {/if}

        <div class="flex flex-col gap-3 rounded-2xl border border-white/[0.08] bg-surface-card p-3 shadow-card sm:p-4">
          {#if voice.state !== 'idle'}
            <div class="flex min-w-0 flex-wrap items-center gap-2 rounded-xl border border-white/[0.08] bg-sidebar px-2.5 py-2 text-[12px]" role="status" aria-live="polite">
              <span class="relative flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
                {#if voice.recording}<span class="absolute -inset-1 animate-ping rounded-full border border-brand/40"></span>{/if}
                <span class="h-1.5 w-1.5 rounded-full {voice.state === 'transcribing' ? 'animate-pulse bg-brand' : voice.recording ? 'bg-brand' : 'bg-status-failed'}"></span>
              </span>
              <span class="shrink-0 text-fg-control">
                {#if voice.recording}Recording {voice.clock} · tap the mic to stop
                {:else if voice.state === 'transcribing'}Transcribing…
                {:else}Transcription failed{/if}
              </span>
              {#if voice.state === 'failed'}
                <span class="min-w-0 flex-1 truncate text-fg-4">{voice.error}</span>
                <button
                  type="button"
                  class="ui-press shrink-0 rounded-lg border border-white/[0.08] bg-surface-2 px-2 py-0.5 text-[11px] text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1"
                  onclick={() => void voice.retry()}
                >
                  Retry
                </button>
                <button
                  type="button"
                  class="ui-press shrink-0 rounded-lg border border-white/[0.08] bg-surface-2 px-2 py-0.5 text-[11px] text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1"
                  onclick={voice.discard}
                >
                  Discard
                </button>
              {/if}
            </div>
          {/if}
          {#if isNew}
            <div class="grid gap-3 sm:grid-cols-2">
              <label class="flex flex-col gap-1.5">
                <span class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">Template</span>
                <select
                  aria-label="Doc template"
                  class="w-full rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5 font-display text-base text-fg outline-none transition-colors focus:border-brand/50 sm:text-[13px]"
                  bind:value={template}
                >
                  {#each TEMPLATES as item (item.value)}
                    <option value={item.value}>{item.label}</option>
                  {/each}
                </select>
              </label>
              {#if usesSpec}
                <label class="flex flex-col gap-1.5">
                  <span class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">Spec</span>
                  <input
                    type="text"
                    aria-label="Spec slug"
                    placeholder={template === 'issue' ? 'Spec slug (optional)' : 'Spec slug (required)'}
                    class="w-full rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5 font-display text-base text-fg outline-none transition-colors placeholder:text-fg-subtle focus:border-brand/50 sm:text-[13px]"
                    bind:value={specSlug}
                    oninput={() => (dirty = true)}
                  />
                </label>
              {/if}
            </div>
            <div class="flex flex-col gap-1.5">
              <div class="flex min-h-7 items-center justify-between gap-2">
                <span class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">Title</span>
                {#if transcribeEnabled}
                  <button
                    type="button"
                    class="ui-press grid size-7 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-surface-2 text-fg-4 transition-colors hover:border-brand/35 hover:text-accent-local-fg disabled:opacity-50 max-sm:size-11 {voice.recording && voiceTarget === 'title' ? 'border-brand/40 bg-brand/15 text-accent-local-fg' : ''}"
                    aria-label={voice.recording && voiceTarget === 'title' ? 'Stop recording' : 'Dictate doc title'}
                    title={voice.recording && voiceTarget === 'title' ? 'Stop recording' : 'Dictate doc title'}
                    disabled={voice.state === 'transcribing' || (voice.recording && voiceTarget !== 'title')}
                    onclick={() => dictate('title')}
                  >
                    {#if voice.state === 'transcribing' && voiceTarget === 'title'}
                      <span class="size-3.5 animate-spin rounded-full border-2 border-fg-4 border-t-transparent"></span>
                    {:else}
                      <Mic class="size-3.5" />
                    {/if}
                  </button>
                {/if}
              </div>
              <input
                bind:this={titleInput}
                type="text"
                aria-label="Doc title"
                placeholder="Short summary"
                class="w-full rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5 font-display text-base text-fg outline-none transition-colors placeholder:text-fg-subtle focus:border-brand/50 sm:text-[13px]"
                bind:value={title}
                oninput={() => (dirty = true)}
              />
            </div>
          {/if}
          <div class="flex flex-col gap-1.5">
            <div class="flex min-h-7 items-center justify-between gap-2">
              <span class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">Description · Markdown</span>
              {#if transcribeEnabled}
                <button
                  type="button"
                  class="ui-press grid size-7 shrink-0 place-items-center rounded-lg border border-white/[0.08] bg-surface-2 text-fg-4 transition-colors hover:border-brand/35 hover:text-accent-local-fg disabled:opacity-50 max-sm:size-11 {voice.recording && voiceTarget === 'text' ? 'border-brand/40 bg-brand/15 text-accent-local-fg' : ''}"
                  aria-label={voice.recording && voiceTarget === 'text' ? 'Stop recording' : 'Dictate doc description'}
                  title={voice.recording && voiceTarget === 'text' ? 'Stop recording' : 'Dictate doc description'}
                  disabled={voice.state === 'transcribing' || (voice.recording && voiceTarget !== 'text')}
                  onclick={() => dictate('text')}
                >
                  {#if voice.state === 'transcribing' && voiceTarget === 'text'}
                    <span class="size-3.5 animate-spin rounded-full border-2 border-fg-4 border-t-transparent"></span>
                  {:else}
                    <Mic class="size-3.5" />
                  {/if}
                </button>
              {/if}
            </div>
            {#if sourceMode}
              <textarea
                bind:this={textInput}
                aria-label="Doc text"
                class="min-h-[320px] w-full resize-y rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5 font-mono text-base leading-6 text-fg outline-none transition-colors focus:border-brand/50 sm:text-[13px]"
                bind:value={text}
                oninput={() => (dirty = true)}
              ></textarea>
            {:else}
              <div bind:this={editorWrap} class="min-h-[320px] rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5">
                {#if EditorComponent}
                  <EditorComponent
                    bind:this={editorRef}
                    value={editorBody}
                    onchange={handleBodyChange}
                    upload={upload}
                    onerror={(message) => { errorMessage = message; }}
                    onuploadcancel={() => { pendingUploadSaves = Math.max(0, pendingUploadSaves - 1); }}
                    resolveSrc={resolveSrc}
                    onaction={async (prompt) => {
                      const result = await handleOpenUIAction(prompt);
                      if (result && result.ok === false) {
                        throw new Error(result.message || 'Could not send answers.');
                      }
                    }}
                    context={docContextMap}
                  />
                {:else}
                  <p class="py-8 text-center text-[12.5px] text-fg-4" role="status">Loading editor…</p>
                {/if}
              </div>
            {/if}
          </div>
          {#if changedOnDisk}
            <p class="text-[11.5px] text-fg-4">Saving writes your text over the disk version.</p>
          {/if}
        </div>
      </div>
    </div>
  {/if}
</div>
