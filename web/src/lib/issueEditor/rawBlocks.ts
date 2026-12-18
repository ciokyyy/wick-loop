import { Extension, Node } from '@tiptap/core';
import type { Editor } from '@tiptap/core';
import { DOMParser as PMDOMParser, Fragment, Mark, type Node as PMNode, type Schema } from '@tiptap/pm/model';
import { Plugin } from '@tiptap/pm/state';
import { Mapping } from '@tiptap/pm/transform';
import { marked } from 'marked';
import { renderMarkdown } from '../markdown';

export const PRESERVE_RAW_META = 'preserveRaw';

type AnyToken = {
  type: string;
  raw: string;
  lang?: string;
  text?: string;
  tokens?: AnyToken[];
  items?: AnyToken[];
};

function withAttrs(node: PMNode, attrs: Record<string, unknown>): PMNode {
  return node.type.create({ ...node.attrs, ...attrs }, node.content, node.marks);
}

function sameNodeIgnoringRaw(a: PMNode, b: PMNode): boolean {
  if (a.type !== b.type || !Mark.sameSet(a.marks, b.marks)) return false;
  const keys = new Set([...Object.keys(a.attrs), ...Object.keys(b.attrs)]);
  for (const key of keys) {
    if (key === 'raw') continue;
    if (a.attrs[key] !== b.attrs[key]) return false;
  }
  return a.content.eq(b.content);
}

function rawBlockNode(schema: Schema, raw: string, before: string, tail: string): PMNode {
  return schema.nodes.rawBlock!.create({ source: raw, raw, before, tail });
}

function hasUnsupportedToken(token: AnyToken): boolean {
  if (token.type === 'html' || token.type === 'table') return true;
  if (token.items?.some(hasUnsupportedToken)) return true;
  if (token.tokens?.some(hasUnsupportedToken)) return true;
  return false;
}

function parseFence(raw: string): { fence: string; info: string; closed: boolean } | null {
  const newline = raw.indexOf('\n');
  const firstLine = newline === -1 ? raw : raw.slice(0, newline);
  const match = /^[ \t]{0,3}(`{3,}|~{3,})[ \t]*([^\n]*)$/.exec(firstLine);
  if (!match) return null;
  const fence = match[1]!;
  const info = match[2]!.trim();
  const char = fence[0] === '`' ? '`' : '~';
  const closeRe = new RegExp('^[ \\t]{0,3}' + char + '{' + fence.length + ',}[ \\t]*$');
  const lines = raw.split('\n');
  let last = lines.length - 1;
  while (last >= 0 && lines[last] === '') last--;
  const closed = last > 0 && closeRe.test(lines[last] ?? '');
  return { fence, info, closed };
}

function parseSegment(segment: string, schema: Schema): PMNode | null {
  const html = marked.parse(segment, { gfm: true, breaks: true, async: false }) as string;
  const host = document.createElement('div');
  host.innerHTML = html;
  const parsed = PMDOMParser.fromSchema(schema).parse(host);
  const children: PMNode[] = [];
  parsed.forEach((child) => {
    children.push(child);
  });
  return children.length === 1 ? children[0]! : null;
}

export function parseBody(body: string, schema: Schema): PMNode {
  const tokens = marked.lexer(body ?? '', { gfm: true, breaks: true }) as unknown as AnyToken[];
  const nodes: PMNode[] = [];
  let gap = '';
  for (const token of tokens) {
    const raw = token.raw ?? '';
    if (token.type === 'space') {
      gap += raw;
      continue;
    }
    const before = gap;
    gap = '';
    const tail = /\n+$/.exec(raw)?.[0] ?? '';
    let node: PMNode | null = null;
    if (token.type === 'code') {
      const fence = parseFence(raw);
      if (fence && fence.info.toLowerCase() === 'openui') {
        node = schema.nodes.openui!.create({
          fence: fence.fence,
          info: fence.info,
          source: token.text ?? '',
          closed: fence.closed,
          raw,
          before,
          tail
        });
      } else if (fence && !fence.closed) {
        node = rawBlockNode(schema, raw, before, tail);
      }
    }
    if (!node) {
      const supported = ['paragraph', 'heading', 'list', 'blockquote', 'hr', 'code'].includes(token.type);
      if (!supported || hasUnsupportedToken(token)) {
        node = rawBlockNode(schema, raw, before, tail);
      } else {
        const parsed = parseSegment(raw, schema);
        node = parsed
          ? parsed.type.create({ ...parsed.attrs, raw, before, tail }, parsed.content, parsed.marks)
          : rawBlockNode(schema, raw, before, tail);
      }
    }
    nodes.push(node);
  }
  if (nodes.length === 0) nodes.push(schema.nodes.paragraph!.create({ raw: '', before: '', tail: '' }, null));
  return schema.topNodeType.create({ trailing: gap }, Fragment.fromArray(nodes));
}

type NodeSerializer = (node: PMNode) => string;

export function tiptapNodeSerializer(editor: Editor): NodeSerializer {
  return (node) => {
    const storage = (editor.storage as unknown as { markdown?: { serializer?: { serialize(content: unknown): string } } }).markdown;
    const serializer = storage?.serializer;
    if (!serializer) return node.textContent;
    return serializer.serialize(node.type.schema.topNodeType.create(null, node));
  };
}

export function serializeBody(doc: PMNode, serializeNode: NodeSerializer): string {
  let out = '';
  let first = true;
  doc.forEach((node) => {
    const before = node.attrs.before;
    if (first) {
      if (typeof before === 'string') out += before;
      first = false;
    } else if (typeof before === 'string') {
      if (before === '' && out && !out.endsWith('\n')) out += '\n\n';
      else out += before;
    } else if (out) {
      if (!out.endsWith('\n')) out += '\n\n';
      else if (!out.endsWith('\n\n')) out += '\n';
    }
    const raw = node.attrs.raw;
    if (typeof raw === 'string') {
      out += raw;
    } else {
      const tail = typeof node.attrs.tail === 'string' ? node.attrs.tail : '';
      out += serializeNode(node).replace(/\n+$/, '') + tail;
    }
  });
  const trailing = doc.attrs.trailing;
  if (typeof trailing === 'string') out += trailing;
  return out;
}

export const RawPreservation = Extension.create({
  name: 'rawPreservation',
  addGlobalAttributes() {
    const attr = { default: null, parseHTML: () => null, renderHTML: () => ({}) };
    return [
      {
        types: 'nodes',
        attributes: { raw: attr, before: attr, tail: attr, trailing: attr }
      }
    ];
  },
  addProseMirrorPlugins() {
    return [
      new Plugin({
        appendTransaction(transactions, oldState, newState) {
          if (!transactions.some((tr) => tr.docChanged)) return null;
          if (transactions.some((tr) => tr.getMeta(PRESERVE_RAW_META))) return null;
          const mapping = new Mapping();
          for (const tr of transactions) mapping.appendMapping(tr.mapping);
          const oldEntries: { node: PMNode; start: number; end: number }[] = [];
          let oldPos = 0;
          oldState.doc.forEach((node) => {
            const start = mapping.map(oldPos, 1);
            const end = mapping.map(oldPos + node.nodeSize, -1);
            if (end > start) oldEntries.push({ node, start, end });
            oldPos += node.nodeSize;
          });
          const entries: { node: PMNode; start: number; end: number }[] = [];
          let pos = 0;
          newState.doc.forEach((node) => {
            entries.push({ node, start: pos, end: pos + node.nodeSize });
            pos += node.nodeSize;
          });
          let changed = false;
          for (const entry of entries) {
            const untouched = oldEntries.some(
              (old) => old.start === entry.start && old.end === entry.end && sameNodeIgnoringRaw(old.node, entry.node)
            );
            if (!untouched) {
              entry.node = withAttrs(entry.node, { raw: null });
              changed = true;
            }
          }
          for (const old of oldEntries) {
            const inside = entries.filter((entry) => entry.start >= old.start && entry.end <= old.end);
            if (inside.length <= 1) continue;
            const before = old.node.attrs.before ?? null;
            const tail = old.node.attrs.tail ?? null;
            inside.forEach((entry, index) => {
              entry.node = withAttrs(entry.node, {
                before: index === 0 ? before : null,
                tail: index === inside.length - 1 ? tail : null
              });
            });
            changed = true;
          }
          if (!changed) return null;
          const tr = newState.tr;
          let offset = 0;
          for (const entry of entries) {
            const current = newState.doc.nodeAt(offset);
            if (current && !current.eq(entry.node)) {
              tr.setNodeMarkup(offset, undefined, entry.node.attrs);
            }
            offset += entry.node.nodeSize;
          }
          if (!tr.docChanged) return null;
          tr.setMeta(PRESERVE_RAW_META, true);
          return tr;
        }
      })
    ];
  }
});

export const RawBlock = Node.create({
  name: 'rawBlock',
  group: 'block',
  atom: true,
  selectable: true,
  addAttributes() {
    return {
      source: {
        default: '',
        parseHTML: (element) => element.getAttribute('data-raw-source') ?? '',
        renderHTML: () => ({})
      }
    };
  },
  parseHTML() {
    return [{ tag: 'div[data-raw-block]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', { ...HTMLAttributes, 'data-raw-block': '' }];
  },
  addNodeView() {
    return ({ node, editor, getPos }) => {
      let current = node;
      let editing = false;
      const dom = document.createElement('div');
      dom.className = 'raw-block';
      dom.dataset.testid = 'raw-block';
      const preview = document.createElement('div');
      preview.className = 'raw-block-preview';
      const controls = document.createElement('div');
      controls.className = 'raw-block-controls';
      const editButton = document.createElement('button');
      editButton.type = 'button';
      editButton.textContent = 'Edit source';
      const editorWrap = document.createElement('div');
      editorWrap.hidden = true;
      const textarea = document.createElement('textarea');
      textarea.setAttribute('aria-label', 'Raw block source');
      textarea.dataset.testid = 'raw-block-source';
      textarea.value = current.attrs.source ?? '';
      const doneButton = document.createElement('button');
      doneButton.type = 'button';
      doneButton.textContent = 'Done';
      editorWrap.append(textarea, doneButton);
      controls.append(editButton);
      dom.append(preview, controls, editorWrap);

      const renderPreview = () => {
        preview.innerHTML = renderMarkdown(current.attrs.source ?? '');
      };
      const updateSource = (source: string) => {
        const pos = getPos();
        if (typeof pos !== 'number') return;
        const tr = editor.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, source, raw: null });
        editor.view.dispatch(tr);
      };
      editButton.addEventListener('click', () => {
        editing = true;
        textarea.value = current.attrs.source ?? '';
        editorWrap.hidden = false;
        textarea.focus();
      });
      doneButton.addEventListener('click', () => {
        editing = false;
        editorWrap.hidden = true;
      });
      textarea.addEventListener('input', () => updateSource(textarea.value));
      renderPreview();
      dom.contentEditable = 'false';

      return {
        dom,
        update(updatedNode) {
          if (updatedNode.type !== current.type) return false;
          const changed = updatedNode.attrs.source !== current.attrs.source;
          current = updatedNode;
          if (changed) {
            renderPreview();
            if (!editing) textarea.value = current.attrs.source ?? '';
          }
          return true;
        },
        destroy() {},
        stopEvent(event) {
          return event.target instanceof globalThis.Node && dom.contains(event.target);
        },
        ignoreMutation() {
          return true;
        }
      };
    };
  },
  addStorage() {
    return {
      markdown: {
        serialize(state: { write: (text: string) => void }, node: PMNode) {
          state.write(node.attrs.source ?? '');
        }
      }
    };
  }
});
