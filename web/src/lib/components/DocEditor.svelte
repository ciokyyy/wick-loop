<script lang="ts">
  import { Editor } from '@tiptap/core';
  import StarterKit from '@tiptap/starter-kit';
  import Image from '@tiptap/extension-image';
  import { Markdown } from 'tiptap-markdown';
  import { getAllContexts, onMount } from 'svelte';
  import { IMAGE_TYPES, MAX_IMAGE_BYTES } from '$lib/images';
  import {
    PRESERVE_RAW_META,
    RawBlock,
    RawPreservation,
    parseBody,
    serializeBody,
    tiptapNodeSerializer
  } from '$lib/issueEditor/rawBlocks';
  import { OpenUINode, type OpenUIRuntime } from '$lib/issueEditor/OpenUINode';
  import { templateDiagnostics, type DocTemplate } from '$lib/docs';

  type Props = {
    value: string;
    onchange?: (body: string) => void;
    upload?: (file: File) => Promise<string>;
    onerror?: (message: string) => void;
    onuploadcancel?: () => void;
    resolveSrc?: (path: string) => string;
    onaction?: ((prompt: string) => void | Promise<void>) | null;
    context?: Map<any, any>;
    template?: DocTemplate | null;
    looseIssue?: boolean;
  };

  const inheritedContexts = getAllContexts();
  let {
    value,
    onchange,
    upload,
    onerror,
    onuploadcancel,
    resolveSrc,
    onaction,
    context = inheritedContexts,
    template = null,
    looseIssue = false
  }: Props = $props();

  let host: HTMLDivElement;
  let editor: Editor | null = null;
  let ready = $state(false);
  let focused = $state(false);
  let lastEmitted = '';
  let currentBody = $state(value);
  const diagnostics = $derived(templateDiagnostics(currentBody, template, looseIssue));
  function imageStem(path: string): string {
    const name = path.split('/').pop() ?? path;
    return name.replace(/\.[^.]+$/, '') || name;
  }

  function resolvedSrc(path: string): string {
    return resolveSrc ? resolveSrc(path) : path;
  }

  function resetDoc(instance: Editor, text: string) {
    const parsed = parseBody(text, instance.schema);
    const tr = instance.state.tr;
    tr.replaceWith(0, instance.state.doc.content.size, parsed.content);
    tr.setDocAttribute('trailing', parsed.attrs.trailing);
    tr.setMeta('preventUpdate', true);
    tr.setMeta(PRESERVE_RAW_META, true);
    instance.view.dispatch(tr);
  }

  function extractFiles(transfer: DataTransfer | null | undefined): File[] {
    const files: File[] = [];
    if (!transfer) return files;
    const list = transfer.files as unknown as ArrayLike<File> & { item?: (index: number) => File | null } | null;
    if (list && list.length) {
      for (let i = 0; i < list.length; i += 1) {
        const file = list.item?.(i) ?? list[i];
        if (file) files.push(file);
      }
    }
    if (!files.length && transfer.items) {
      for (let i = 0; i < transfer.items.length; i += 1) {
        const item = transfer.items[i];
        if (item?.kind === 'file') {
          const file = item.getAsFile?.();
          if (file) files.push(file);
        }
      }
    }
    return files;
  }

  async function processFiles(files: File[]) {
    for (const file of files) {
      if (!IMAGE_TYPES.includes(file.type)) {
        onerror?.('Only PNG, JPEG, WebP and GIF images are supported.');
        continue;
      }
      if (file.size > MAX_IMAGE_BYTES) {
        onerror?.('Image is too large (max 10 MiB).');
        continue;
      }
      if (!upload) {
        onerror?.('Image upload is unavailable.');
        continue;
      }
      try {
        const path = await upload(file);
        if (!editor || !path) {
          onuploadcancel?.();
          continue;
        }
        editor
          .chain()
          .insertContent({
            type: 'image',
            attrs: { src: path, alt: imageStem(path), title: null, width: null, height: null }
          })
          .run();
      } catch (error) {
        onerror?.(error instanceof Error ? error.message : String(error));
      }
    }
  }

  function handleFiles(transfer: DataTransfer | null | undefined, event: Event): boolean {
    const files = extractFiles(transfer);
    if (!files.length) return false;
    event.preventDefault();
    void processFiles(files);
    return true;
  }

  function refreshImageSources(resolver: ((path: string) => string) | undefined) {
    const root = editor?.view.dom;
    if (!root) return;
    root.querySelectorAll<HTMLImageElement>('img[data-image-path]').forEach((img) => {
      const path = img.dataset.imagePath ?? '';
      img.setAttribute('src', resolver ? resolver(path) : path);
    });
  }

  export function insertText(text: string) {
    const instance = editor;
    if (!instance) return;
    const { from, to } = instance.state.selection;
    const tr = instance.state.tr.insertText(text, from, to);
    instance.view.dispatch(tr);
  }

  onMount(() => {
    const runtime: OpenUIRuntime = {
      readContext: () => context,
      readAction: () => onaction
    };
    const imageExtension = Image.extend({
      addAttributes() {
        return {
          src: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('src') },
          alt: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('alt') },
          title: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('title') },
          width: { default: null },
          height: { default: null }
        };
      },
      addNodeView() {
        return ({ node }) => {
          let current = node;
          const img = document.createElement('img');
          img.draggable = false;
          const apply = (updated: typeof current) => {
            const src = typeof updated.attrs.src === 'string' ? updated.attrs.src : '';
            img.dataset.imagePath = src;
            img.setAttribute('src', resolvedSrc(src));
            if (typeof updated.attrs.alt === 'string') img.setAttribute('alt', updated.attrs.alt);
            else img.removeAttribute('alt');
            if (typeof updated.attrs.title === 'string') img.setAttribute('title', updated.attrs.title);
            else img.removeAttribute('title');
            if (updated.attrs.width != null) img.setAttribute('width', String(updated.attrs.width));
            else img.removeAttribute('width');
            if (updated.attrs.height != null) img.setAttribute('height', String(updated.attrs.height));
            else img.removeAttribute('height');
          };
          apply(current);
          return {
            dom: img,
            update(updated) {
              if (updated.type !== current.type) return false;
              current = updated;
              apply(updated);
              return true;
            }
          };
        };
      }
    }).configure({ inline: true, allowBase64: false });

    const openuiExtension = OpenUINode.configure({ runtime });
    const instance = new Editor({
      element: host,
      extensions: [
        RawPreservation,
        StarterKit.configure({ trailingNode: false }),
        imageExtension,
        RawBlock,
        openuiExtension,
        Markdown
      ],
      editorProps: {
        attributes: { class: 'doc-editor-content', 'aria-label': 'Doc body' },
        handlePaste: (_view, event) => handleFiles(event.clipboardData, event),
        handleDrop: (_view, event) => handleFiles(event.dataTransfer, event)
      },
      onFocus: () => {
        focused = true;
      },
      onBlur: () => {
        focused = false;
      },
      onUpdate: ({ editor: currentEditor }) => {
        const body = serializeBody(currentEditor.state.doc, tiptapNodeSerializer(currentEditor));
        lastEmitted = body;
        currentBody = body;
        onchange?.(body);
      }
    });
    editor = instance;
    resetDoc(instance, value);
    lastEmitted = value;
    currentBody = value;
    ready = true;
    return () => {
      ready = false;
      focused = false;
      editor?.destroy();
      editor = null;
    };
  });

  $effect(() => {
    if (!ready || !editor) return;
    if (value !== lastEmitted && !focused && !editor.isFocused) {
      resetDoc(editor, value);
      lastEmitted = value;
      currentBody = value;
    }
  });

  $effect(() => {
    if (!ready || !editor) return;
    refreshImageSources(resolveSrc);
  });
</script>

<div class="flex min-w-0 flex-col gap-2">
  {#if diagnostics.length > 0}
    <div class="rounded-xl border border-status-warn/30 bg-status-warn/10 px-3 py-2.5 text-[12px] text-status-warn-strong" role="status" data-testid="doc-template-diagnostics">
      <p class="flex items-center gap-2 font-medium">
        <span aria-hidden="true">!</span>
        <span>Template checks ({diagnostics.length})</span>
      </p>
      <ul class="mt-1 list-disc space-y-0.5 pl-5">
        {#each diagnostics as diagnostic (`${diagnostic.kind}-${diagnostic.name}`)}
          <li class="break-words">{diagnostic.message}</li>
        {/each}
      </ul>
    </div>
  {/if}
  <div class="relative {ready ? '' : 'min-h-[260px]'}">
    <div class="doc-editor issue-editor" data-testid="doc-editor" bind:this={host}></div>
    {#if !ready}
      <div class="absolute inset-0 grid content-start gap-2.5 rounded-xl bg-sidebar p-1" role="status" aria-label="Loading editor">
        <span class="skeleton-shimmer h-5 w-1/2 rounded-md"></span>
        <span class="skeleton-shimmer h-3.5 w-full rounded-md"></span>
        <span class="skeleton-shimmer h-3.5 w-11/12 rounded-md"></span>
        <span class="skeleton-shimmer h-3.5 w-4/5 rounded-md"></span>
        <span class="skeleton-shimmer h-24 w-full rounded-xl"></span>
        <span class="sr-only">Loading editor…</span>
      </div>
    {/if}
  </div>
</div>
