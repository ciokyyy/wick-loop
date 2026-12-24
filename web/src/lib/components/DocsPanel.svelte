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
  import type { CreateDocRequest, DocDto, DocSummaryDto, IgnoreFixPreview, IgnoreHit } from '$lib/api/types';
  import { pollVisible } from '$lib/buildPoll';
  import { insertIntoComposer } from '$lib/composerInsert.svelte';
  import { toPromptFile } from '$lib/images';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { insertAt } from '$lib/voice';
  import { createVoiceInput } from '$lib/voiceInput.svelte';
  import { DOC_TEMPLATES, acceptDocText, appendGrillAnswers, docTemplate, fixText, groupDocs, hasGrillAnswers, joinFront, normalizeStatus, previewText, proposeIgnoreFix, splitFront } from '$lib/docs';
  import type { DocTemplate } from '$lib/docs';
  import { ISSUE_CONTEXT } from '$lib/openui/issueContext';
  import type { OpenUIActionResult } from '$lib/openui/ActionBar.svelte';
  import DocStatusBadge from './DocStatusBadge.svelte';
  import Switch from './ui/switch.svelte';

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

  let docsLoading = $state(true);
  let editorLoading = $state(false);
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
  let createLocal = $state(false);
  let trackingBusy = $state(false);
  let moveSpec = $state('');
  let moveBusy = $state(false);
  let conflictRetry = $state<{ kind: 'save' | 'tracking' | 'move' | 'ignoreFix'; local?: boolean; spec?: string } | null>(null);
  let ignorePreview = $state<IgnoreFixPreview | null>(null);
  let ignorePreviewError = $state('');
  let ignoreConfirm = $state(false);
  let ignoreApplying = $state(false);
  let previewRequest = 0, ignorePreviewKey = '';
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
  const docEditorTemplate = $derived(isNew ? docTemplate(template) : current ? docTemplate(current.kind) : null);
  const canMove = $derived(Boolean(current && !isNew && current.kind === 'issue' && current.path.startsWith('.wick/docs/issues/')));
  const ignoreHit: IgnoreHit | null = $derived(current && !isNew ? current.ignoreHits?.[0] ?? null : null);
  const ignoreProposal = $derived(ignorePreview ? proposeIgnoreFix(ignorePreview) : null);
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
    const firstHit = doc.ignoreHits?.[0];
    const ignored = Boolean(firstHit);
    const summary: DocSummaryDto = {
      path: doc.path,
      title: doc.title,
      kind: doc.kind,
      status: doc.status,
      resolution: doc.resolution ?? null,
      spec: doc.spec ?? null,
      local: doc.local,
      trackingManaged: doc.trackingManaged,
      ignored,
      ...(firstHit ? { ignoreHit: firstHit } : {})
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
    conflictRetry = null;
    changedOnDisk = false;
    errorMessage = '';
    createLocal = false;
    ignoreConfirm = false;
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
    docsLoading = false;
    docs = result.list;
    const detail = result.detail;
    if (!detail) return;
    const open = untrack(() => current);
    if (!open || open.path !== detail.path) return;
    if (untrack(() => dirty)) {
      if (detail.version !== open.version) changedOnDisk = true;
      return;
    }
    const sameVersion = open.version === detail.version;
    current = { ...detail, warning: detail.warning ?? (sameVersion ? open.warning : undefined) };
    text = detail.text;
    title = detail.title;
    changedOnDisk = false;
    conflict = false;
    errorMessage = '';
    upsertSummary(detail);
  }
  async function refreshNow() {
    docsLoading = true;
    try {
      apply(await load(projectId));
    } catch (error) {
      docsLoading = false;
      setFailure(error);
    }
  }

  $effect(() => {
    const pid = projectId;
    docsLoading = true;
    const stop = pollVisible(() => load(pid), apply, 5000, (error) => {
      docsLoading = false;
      setFailure(error);
    });
    return stop;
  });

  $effect(() => {
    const doc = current;
    const hit = !isNew && doc ? doc.ignoreHits?.[0] ?? null : null;
    const key = doc && hit ? JSON.stringify([doc.path, hit.source, hit.line, hit.pattern]) : '';
    if (key === ignorePreviewKey) return;
    ignorePreviewKey = key;
    const token = ++previewRequest;
    ignorePreview = null;
    ignorePreviewError = '';
    ignoreConfirm = false;
    if (!key || !doc) return;
    void api.ignoreFixPreview(projectId, doc.path).then((preview) => {
      if (token === previewRequest) ignorePreview = preview;
    }).catch((error) => {
      if (token === previewRequest) ignorePreviewError = messageOf(error);
    });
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
    conflictRetry = null;
    changedOnDisk = false;
    errorMessage = '';
    createLocal = false;
    moveSpec = '';
    ignoreConfirm = false;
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
    conflictRetry = null;
    changedOnDisk = false;
    errorMessage = '';
    dirty = false;
    moveSpec = '';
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
    moveSpec = '';
    editorLoading = true;
    current = null;
    isNew = false;
    showDetail = true;
    try {
      const loaded = await api.doc(projectId, path);
      applySaved(loaded);
      sourceMode = false;
      dirty = false;
    } catch (error) {
      showDetail = false;
      setFailure(error);
    } finally {
      editorLoading = false;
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
      conflictRetry = null;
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
        if (conflict) conflictRetry = { kind: 'save' };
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
    if (createLocal) payload.local = true;
    return payload;
  }

  function missingCreateField(): 'title' | 'spec' | null {
    if (!title.trim()) return 'title';
    if ((template === 'decisions' || template === 'design') && !specSlug.trim()) return 'spec';
    return null;
  }

  async function save() {
    if (saving) return;
    if (isNew || !current) {
      const missing = missingCreateField();
      if (missing) {
        errorMessage = missing === 'title' ? 'Title is required.' : 'Spec is required.';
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
    if (conflictRetry?.kind === 'tracking' && conflictRetry.local !== undefined) {
      await setTracking(conflictRetry.local, true);
    } else if (conflictRetry?.kind === 'move') {
      await moveIssue(true, conflictRetry.spec ?? moveSpec);
    } else if (conflictRetry?.kind === 'ignoreFix') {
      await reloadIgnoreFix();
    } else {
      await saveCurrent(true);
    }
  }

  async function acceptDoc() {
    if (!current || saving) return;
    if (normalizeStatus(current.status, current.resolution).status !== 'in-progress') return;
    if (!splitFront(text).front) {
      errorMessage = 'Frontmatter is required before accepting.';
      return;
    }
    const nextText = acceptDocText(text);
    const previousText = text;
    const previousDirty = dirty;
    text = nextText;
    saving = true;
    errorMessage = '';
    conflict = false;
    conflictRetry = null;
    try {
      const saved = await api.saveDoc(projectId, {
        path: current.path,
        text: nextText,
        baseVersion: current.version
      });
      applySaved(saved);
    } catch (error) {
      text = previousText;
      dirty = previousDirty;
      setFailure(error);
      if (conflict) conflictRetry = { kind: 'save' };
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
    conflictRetry = null;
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
      if (conflict) conflictRetry = { kind: 'save' };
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
    conflictRetry = null;
    try {
      const loaded = await api.doc(projectId, current.path);
      applySaved(loaded);
    } catch (error) {
      setFailure(error);
    } finally {
      saving = false;
    }
  }

  async function ensureDoc(): Promise<DocDto> {
    if (current && !isNew) return current;
    const missing = missingCreateField();
    if (missing) throw new Error(missing === 'title' ? 'Add a title first' : 'Add a spec first');
    const created = await api.createDoc(projectId, createPayload());
    applySaved(created);
    return created;
  }

  async function upload(file: File): Promise<string> {
    await uploadSaveChain;
    errorMessage = '';
    const doc = await ensureDoc();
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

  async function setTracking(local: boolean, force = false) {
    if (!current || isNew || trackingBusy || saving) return;
    if (dirty) {
      await saveCurrent(false);
      if (!current || dirty) return;
    }
    if (!current) return;
    const doc = current;
    trackingBusy = true;
    errorMessage = '';
    conflict = false;
    conflictRetry = null;
    try {
      const updated = await api.setDocTracking(projectId, {
        path: doc.path,
        local,
        baseVersion: doc.version,
        ...(force ? { force: true } : {})
      });
      applySaved(updated);
    } catch (error) {
      setFailure(error);
      if (conflict) conflictRetry = { kind: 'tracking', local };
    } finally {
      trackingBusy = false;
    }
  }

  async function moveIssue(force = false, targetSpec = moveSpec) {
    if (!current || moveBusy || saving || !canMove) return;
    const spec = targetSpec.trim();
    if (!spec) {
      errorMessage = 'Spec is required to move this issue.';
      return;
    }
    if (dirty) {
      await saveCurrent(false);
      if (!current || dirty) return;
    }
    const doc = current;
    moveBusy = true;
    errorMessage = '';
    conflict = false;
    conflictRetry = null;
    try {
      const moved = await api.moveDoc(projectId, {
        path: doc.path,
        spec,
        baseVersion: doc.version,
        ...(force ? { force: true } : {})
      });
      docs = docs.filter((item) => item.path !== doc.path);
      applySaved(moved);
      moveSpec = '';
    } catch (error) {
      setFailure(error);
      if (conflict) conflictRetry = { kind: 'move', spec };
    } finally {
      moveBusy = false;
    }
  }

  async function reloadIgnoreFix() {
    const doc = current;
    if (!doc) return;
    const token = ++previewRequest;
    ignorePreview = null;
    ignorePreviewError = '';
    ignoreConfirm = false;
    conflict = false;
    conflictRetry = null;
    errorMessage = '';
    try {
      const preview = await api.ignoreFixPreview(projectId, doc.path);
      if (token === previewRequest) ignorePreview = preview;
    } catch (error) {
      if (token === previewRequest) setFailure(error);
    }
  }

  async function applyIgnoreFixEdit() {
    if (!current || isNew || ignoreApplying || !ignorePreview) return;
    const doc = current;
    const preview = ignorePreview;
    const proposal = proposeIgnoreFix(preview);
    ignoreApplying = true;
    errorMessage = '';
    try {
      const result = await api.applyIgnoreFix(projectId, {
        path: doc.path,
        source: preview.source,
        line: preview.line,
        baseVersion: preview.sourceVersion,
        edit: proposal.edit
      });
      const remaining = result.remainingHits.filter((hit) => hit.path === doc.path);
      current = { ...doc, ignoreHits: remaining };
      const affected = new Set(result.affectedPaths);
      docs = docs.map((item) => {
        if (item.path !== doc.path && !affected.has(item.path)) return item;
        const hit = result.remainingHits.find((entry) => entry.path === item.path) ?? null;
        return { ...item, ignored: Boolean(hit), ignoreHit: hit };
      });
      ignoreConfirm = false;
    } catch (error) {
      setFailure(error);
      if (conflict) conflictRetry = { kind: 'ignoreFix' };
    } finally {
      ignoreApplying = false;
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
        {#if item.ignored}
          <span class="inline-flex items-center rounded-md border border-status-warn/30 bg-status-warn/10 px-1.5 py-0.5 font-mono text-[9.5px] text-status-warn-strong" data-testid="doc-ignored">Ignored</span>
        {/if}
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

        {#if docsLoading && docs.length === 0}
          <div class="grid gap-2.5" role="status" aria-label="Loading docs">
            {#each [0, 1, 2] as item (item)}
              <div class="flex items-center gap-2.5 rounded-2xl border border-white/[0.08] bg-surface-card p-3">
                <span class="skeleton-shimmer size-8 shrink-0 rounded-lg"></span>
                <div class="min-w-0 flex-1 space-y-1.5">
                  <span class="skeleton-shimmer block h-3.5 w-2/5 rounded-md"></span>
                  <span class="skeleton-shimmer block h-3 w-1/3 rounded-md"></span>
                </div>
              </div>
            {/each}
            <span class="sr-only">Loading docs…</span>
          </div>
        {:else if docs.length === 0 && !errorMessage}
          <div class="flex flex-col items-center gap-2 rounded-2xl border border-dashed border-white/[0.1] bg-surface-card/60 px-4 py-10 text-center" role="status">
            <span class="grid size-10 place-items-center rounded-2xl bg-surface-2 text-fg-soft">
              <FileText class="size-5" />
            </span>
            <p class="font-display text-[13px] font-medium text-fg-2">No docs yet</p>
            <p class="max-w-[280px] text-[11.5px] leading-relaxed text-fg-4">Create a decision, design, issue, ADR, or guide with New.</p>
          </div>
        {:else if docs.length > 0}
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
        {#if editorLoading}
          <div class="grid gap-3 py-1" role="status" aria-label="Loading editor">
            <div class="flex items-center gap-2.5">
              <span class="skeleton-shimmer size-9 shrink-0 rounded-xl"></span>
              <div class="min-w-0 flex-1 space-y-2">
                <span class="skeleton-shimmer block h-3 w-16 rounded-md"></span>
                <span class="skeleton-shimmer block h-5 w-1/2 rounded-md"></span>
                <span class="skeleton-shimmer block h-3 w-2/5 rounded-md"></span>
              </div>
            </div>
            <div class="flex flex-wrap gap-2">
              <span class="skeleton-shimmer h-9 w-24 rounded-xl"></span>
              <span class="skeleton-shimmer h-9 w-16 rounded-xl"></span>
              <span class="skeleton-shimmer ml-auto h-9 w-20 rounded-xl"></span>
            </div>
            <div class="grid gap-2.5 rounded-2xl border border-white/[0.08] bg-surface-card p-4 shadow-card">
              <span class="skeleton-shimmer h-4 w-1/3 rounded-md"></span>
              <span class="skeleton-shimmer h-3.5 w-full rounded-md"></span>
              <span class="skeleton-shimmer h-3.5 w-11/12 rounded-md"></span>
              <span class="skeleton-shimmer h-24 w-full rounded-xl border border-white/[0.06]"></span>
            </div>
            <span class="sr-only">Loading editor…</span>
          </div>
        {:else}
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
          <div class="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
            {#if current && !isNew}
              {#if current.trackingManaged}
                <div class="flex min-h-8 items-center gap-1.5 rounded-xl border border-white/[0.08] bg-surface-sunken px-2">
                  <Switch checked={!current.local} disabled={saving || trackingBusy || moveBusy} label="Tracked" title={current.local ? 'Local only' : 'Tracked'} onchange={(checked) => void setTracking(!checked)} />
                  <span class="font-mono text-[10px] text-fg-control" data-testid="tracking-state">{current.local ? 'Local only' : 'Tracked'}</span>
                </div>
              {:else}
                <span class="inline-flex min-h-8 items-center rounded-xl border border-white/[0.08] bg-surface-sunken px-2.5 font-mono text-[10px] text-fg-soft" data-testid="tracked-pill">Tracked</span>
              {/if}
            {/if}
            <button
              type="button"
              class="ui-press inline-flex h-8 shrink-0 items-center gap-1.5 rounded-xl border border-white/[0.08] px-2.5 text-[12px] font-medium transition-colors max-sm:min-h-11 {sourceMode ? 'bg-surface-tab-active text-fg-1 shadow-sm' : 'bg-surface-sunken text-fg-4 hover:text-fg-1'}"
              aria-pressed={sourceMode}
              onclick={toggleSource}
            >
              Source
            </button>
          </div>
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
            class="ui-press inline-flex h-9 items-center gap-1.5 rounded-xl bg-brand px-3 font-display text-[12px] font-semibold text-brand-fg shadow-[0_8px_20px_-10px_rgba(235,83,36,0.9)] transition-colors hover:bg-brand-strong disabled:bg-surface-2 disabled:text-fg-disabled disabled:shadow-none disabled:opacity-100 max-sm:min-h-11"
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
              class="ui-press inline-flex min-h-9 items-center rounded-xl bg-brand px-3 font-display text-[12px] font-semibold text-brand-fg max-sm:min-h-11 disabled:bg-surface-2 disabled:text-fg-disabled disabled:shadow-none disabled:opacity-100"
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

        {#if current?.warning}
          <p class="flex items-start gap-2 rounded-2xl border border-status-warn/30 bg-status-warn/10 px-3 py-2.5 text-[12.5px] text-status-warn-strong" role="status" data-testid="doc-warning">
            <TriangleAlert class="mt-0.5 size-4 shrink-0" />
            <span class="min-w-0 break-words">{current.warning}</span>
          </p>
        {/if}

        {#if canMove}
          <div class="flex flex-wrap items-end gap-2 rounded-2xl border border-white/[0.08] bg-surface-card p-3 shadow-card" data-testid="move-to-spec">
            <label class="flex min-w-[180px] flex-1 flex-col gap-1">
              <span class="font-mono text-[9.5px] tracking-[0.1em] text-fg-soft uppercase">Move to spec</span>
              <input
                type="text"
                aria-label="Target spec"
                placeholder="Spec slug"
                class="w-full rounded-xl border border-white/[0.08] bg-sidebar px-3 py-2.5 font-display text-base text-fg outline-none transition-colors placeholder:text-fg-subtle focus:border-brand/50 sm:text-[13px]"
                bind:value={moveSpec}
              />
            </label>
            <button
              type="button"
              class="ui-press inline-flex h-9 items-center justify-center rounded-xl border border-white/[0.08] bg-surface-control px-3 text-[12px] font-medium text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-50 max-sm:min-h-11"
              disabled={saving || moveBusy}
              onclick={() => void moveIssue()}
            >
              {moveBusy ? 'Moving…' : 'Move to spec'}
            </button>
          </div>
        {/if}

        {#if ignoreHit}
          <div class="flex min-w-0 flex-col gap-2 rounded-2xl border border-status-warn/30 bg-status-warn/10 p-3 text-[12.5px] text-status-warn-strong" role="alert" data-testid="ignore-fix-banner">
            <div class="flex min-w-0 items-start gap-2">
              <TriangleAlert class="mt-0.5 size-4 shrink-0" />
              <div class="min-w-0 flex-1">
                <p class="break-words font-medium">Ignored by git: <span class="font-mono">{ignoreHit.source}:{ignoreHit.line}</span></p>
                <p class="mt-0.5 break-all text-[11.5px]">Rule <code class="font-mono">{ignoreHit.pattern}</code></p>
              </div>
            </div>
            {#if ignorePreview && ignoreProposal}
              <div class="min-w-0 rounded-xl border border-white/[0.08] bg-sidebar/80 p-2.5 text-fg-2">
                <p class="font-medium text-fg-1">Blast radius: {ignorePreview.affectedPaths.length} tracked {ignorePreview.affectedPaths.length === 1 ? 'file' : 'files'}</p>
                {#if ignorePreview.affectedPaths.length > 0}
                  <p class="mt-0.5 truncate font-mono text-[10px] text-fg-soft" title={ignorePreview.affectedPaths.join(', ')}>{ignorePreview.affectedPaths.join(', ')}</p>
                {/if}
                <div class="mt-2 flex min-w-0 flex-col gap-1 font-mono text-[10.5px]">
                  <p class="break-all rounded-lg bg-status-failed/10 px-2 py-1 text-failed-fg">- {ignoreProposal.before}</p>
                  <p class="break-all rounded-lg bg-diff-add-bg px-2 py-1 text-diff-add-fg">+ {ignoreProposal.after}</p>
                </div>
                <p class="mt-2 text-[11.5px]">Proposed edit to <span class="break-all font-mono">{ignorePreview.source}</span>. Nothing changes until you confirm.</p>
                <div class="mt-2 flex flex-wrap items-center gap-2">
                  {#if ignoreConfirm}
                    <button
                      type="button"
                      class="ui-press inline-flex min-h-8 items-center rounded-xl bg-brand px-3 text-[12px] font-semibold text-brand-fg transition-colors hover:bg-brand-strong disabled:bg-surface-2 disabled:text-fg-disabled disabled:shadow-none disabled:opacity-100 max-sm:min-h-11"
                      disabled={ignoreApplying}
                      onclick={() => void applyIgnoreFixEdit()}
                    >
                      {ignoreApplying ? 'Applying…' : 'Confirm apply'}
                    </button>
                    <button
                      type="button"
                      class="ui-press inline-flex min-h-8 items-center rounded-xl border border-white/[0.08] bg-surface-control px-3 text-[12px] font-medium text-fg-control transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-50 max-sm:min-h-11"
                      disabled={ignoreApplying}
                      onclick={() => (ignoreConfirm = false)}
                    >
                      Cancel
                    </button>
                  {:else}
                    <button
                      type="button"
                      class="ui-press inline-flex min-h-8 items-center rounded-xl border border-status-warn/40 bg-surface-control px-3 text-[12px] font-medium text-fg-1 transition-colors hover:border-status-warn max-sm:min-h-11"
                      onclick={() => (ignoreConfirm = true)}
                    >
                      Apply fix
                    </button>
                  {/if}
                </div>
              </div>
            {:else if ignorePreviewError}
              <p class="break-words text-[11.5px]" role="alert">Could not load proposed fix: {ignorePreviewError}</p>
            {:else}
              <p class="text-[11.5px]" role="status">Loading proposed ignore-file fix…</p>
            {/if}
          </div>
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
                  {#each DOC_TEMPLATES as item (item.value)}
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
            <div class="flex flex-wrap items-center gap-2 rounded-xl border border-white/[0.08] bg-surface-sunken px-3 py-2">
              <Switch checked={createLocal} label="Local only" title="Keep this Doc out of git" onchange={(checked) => { createLocal = checked; dirty = true; }} />
              <span class="text-[12px] font-medium text-fg-control">Local only</span>
              <span class="min-w-0 text-[11px] text-fg-4">Keep this Doc out of git.</span>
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
                    template={docEditorTemplate}
                    looseIssue={Boolean(current && !current.spec)}
                  />
                {:else}
                  <div class="grid gap-2.5 py-1" role="status" aria-label="Loading editor">
                    <span class="skeleton-shimmer h-5 w-1/3 rounded-md"></span>
                    <span class="skeleton-shimmer h-3.5 w-full rounded-md"></span>
                    <span class="skeleton-shimmer h-3.5 w-11/12 rounded-md"></span>
                    <span class="skeleton-shimmer h-3.5 w-4/5 rounded-md"></span>
                    <span class="skeleton-shimmer h-24 w-full rounded-xl border border-white/[0.06]"></span>
                    <span class="sr-only">Loading editor…</span>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
          {#if changedOnDisk}
            <p class="text-[11.5px] text-fg-4">Saving writes your text over the disk version.</p>
          {/if}
        </div>
        {/if}
      </div>
    </div>
  {/if}
</div>
