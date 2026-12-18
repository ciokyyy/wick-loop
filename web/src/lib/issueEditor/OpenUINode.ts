import { Node } from '@tiptap/core';
import type { Node as PMNode } from '@tiptap/pm/model';
import { mount, unmount } from 'svelte';
import OpenUIBlock from '../openui/OpenUIBlock.svelte';
import { issueLibrary, parseIssueOpenUI } from '../openui/issueLibrary';

export type OpenUIRuntime = {
  readContext(): Map<any, any> | undefined;
  readAction(): ((prompt: string) => void | Promise<void>) | null | undefined;
};

function defaultRuntime(): OpenUIRuntime {
  return { readContext: () => undefined, readAction: () => null };
}

export const OpenUINode = Node.create({
  name: 'openui',
  group: 'block',
  atom: true,
  selectable: true,
  addOptions() {
    return { runtime: defaultRuntime() as OpenUIRuntime };
  },
  addAttributes() {
    return {
      fence: {
        default: '```',
        parseHTML: (element) => element.getAttribute('data-fence') ?? '```',
        renderHTML: (attrs) => ({ 'data-fence': attrs.fence })
      },
      info: {
        default: 'openui',
        parseHTML: (element) => element.getAttribute('data-info') ?? 'openui',
        renderHTML: (attrs) => ({ 'data-info': attrs.info })
      },
      source: {
        default: '',
        parseHTML: (element) => element.getAttribute('data-source') ?? '',
        renderHTML: (attrs) => ({ 'data-source': attrs.source })
      },
      closed: {
        default: true,
        parseHTML: (element) => element.getAttribute('data-closed') !== 'false',
        renderHTML: (attrs) => ({ 'data-closed': String(attrs.closed) })
      }
    };
  },
  parseHTML() {
    return [{ tag: 'div[data-openui-node]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', { ...HTMLAttributes, 'data-openui-node': '' }];
  },
  addNodeView() {
    return ({ node, editor, getPos }) => {
      let current = node;
      let editing = false;
      let mounted: ReturnType<typeof mount> | null = null;
      const dom = document.createElement('div');
      dom.className = 'openui-node';
      dom.dataset.testid = 'openui-node';
      const target = document.createElement('div');
      const controls = document.createElement('div');
      const editButton = document.createElement('button');
      editButton.type = 'button';
      editButton.textContent = 'Edit source';
      const editorWrap = document.createElement('div');
      editorWrap.hidden = true;
      const textarea = document.createElement('textarea');
      textarea.setAttribute('aria-label', 'OpenUI source');
      textarea.dataset.testid = 'openui-node-source';
      textarea.value = current.attrs.source ?? '';
      const doneButton = document.createElement('button');
      doneButton.type = 'button';
      doneButton.textContent = 'Done';
      editorWrap.append(textarea, doneButton);
      controls.append(editButton);
      dom.append(target, controls, editorWrap);
      dom.contentEditable = 'false';

      const mountBlock = () => {
        if (mounted) unmount(mounted);
        const runtime = this.options.runtime;
        mounted = mount(OpenUIBlock, {
          target,
          props: {
            source: current.attrs.source ?? '',
            closed: current.attrs.closed ?? true,
            library: issueLibrary,
            parse: parseIssueOpenUI,
            onaction: (prompt: string) => runtime?.readAction()?.(prompt) ?? undefined
          },
          context: runtime?.readContext() ?? new Map()
        });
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
      mountBlock();

      return {
        dom,
        update(updatedNode) {
          if (updatedNode.type !== current.type) return false;
          const changed = updatedNode.attrs.source !== current.attrs.source || updatedNode.attrs.closed !== current.attrs.closed;
          current = updatedNode;
          if (changed) {
            mountBlock();
            if (!editing) textarea.value = current.attrs.source ?? '';
          }
          return true;
        },
        destroy() {
          if (mounted) unmount(mounted);
          mounted = null;
        },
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
          const fence = (node.attrs.fence as string | null) || '```';
          const info = (node.attrs.info as string | null) ?? '';
          const source = (node.attrs.source as string | null) ?? '';
          let out = `${fence}${info}\n${source}`;
          if (node.attrs.closed) {
            if (!out.endsWith('\n')) out += '\n';
            out += fence;
          }
          state.write(out);
        }
      }
    };
  }
});
