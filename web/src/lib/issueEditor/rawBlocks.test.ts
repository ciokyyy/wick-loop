import { Editor, getSchema } from '@tiptap/core';
import Image from '@tiptap/extension-image';
import StarterKit from '@tiptap/starter-kit';
import { Markdown } from 'tiptap-markdown';
import { afterAll, describe, expect, it } from 'vitest';
import { joinFront, splitFront } from '$lib/docs';
import {
  PRESERVE_RAW_META,
  RawBlock,
  RawPreservation,
  parseBody,
  serializeBody,
  tiptapNodeSerializer
} from './rawBlocks';
import { OpenUINode } from './OpenUINode';
import f001 from './fixtures/001.md?raw';
import f002 from './fixtures/002.md?raw';
import f003 from './fixtures/003.md?raw';
import f004 from './fixtures/004.md?raw';
import f005 from './fixtures/005.md?raw';
import f006 from './fixtures/006.md?raw';
import f007 from './fixtures/007.md?raw';
import f008 from './fixtures/008.md?raw';
import f009 from './fixtures/009.md?raw';
import f010 from './fixtures/010.md?raw';

const fixtures = [f001, f002, f003, f004, f005, f006, f007, f008, f009, f010];

const StringImage = Image.extend({
  addAttributes() {
    return {
      src: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('src') },
      alt: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('alt') },
      title: { default: null, parseHTML: (element: HTMLElement) => element.getAttribute('title') },
      width: { default: null },
      height: { default: null }
    };
  }
}).configure({ inline: true, allowBase64: false });

function schemaFor() {
  return getSchema([
    RawPreservation,
    StarterKit.configure({ trailingNode: false }),
    StringImage,
    RawBlock,
    OpenUINode,
    Markdown
  ]);
}

const schema = schemaFor();

function createEditor() {
  return new Editor({
    extensions: [
      RawPreservation,
      StarterKit.configure({ trailingNode: false }),
      StringImage,
      RawBlock,
      OpenUINode,
      Markdown
    ]
  });
}

function setBody(editor: Editor, body: string) {
  const parsed = parseBody(body, editor.schema);
  const tr = editor.state.tr;
  tr.replaceWith(0, editor.state.doc.content.size, parsed.content);
  tr.setDocAttribute('trailing', parsed.attrs.trailing);
  tr.setMeta('preventUpdate', true);
  tr.setMeta(PRESERVE_RAW_META, true);
  editor.view.dispatch(tr);
}

function bodyNodes(body: string) {
  const doc = parseBody(body, schema);
  const nodes: { name: string; attrs: Record<string, any> }[] = [];
  doc.forEach((node) => nodes.push({ name: node.type.name, attrs: node.attrs }));
  return nodes;
}

describe('splitFront and joinFront', () => {
  it('keeps every fixture byte-exact', () => {
    for (const text of fixtures) {
      const { front, body } = splitFront(text);
      expect(joinFront(front, body)).toBe(text);
      expect(front.startsWith('---\n')).toBe(true);
      expect(front.endsWith('---\n')).toBe(true);
      expect(body.startsWith('\n')).toBe(true);
    }
    expect(f001.endsWith('\n')).toBe(false);
    expect(f005.endsWith('\n')).toBe(false);
    expect(f006.endsWith('\n')).toBe(true);
    expect(f010.endsWith('\n')).toBe(true);
  });

  it('keeps updated .wick/docs/issues paths in fixtures 001 and 005', () => {
    expect(f001).toContain('.wick/docs/issues/');
    expect(f005).toContain('.wick/docs/issues/');
  });

  it('passes text without frontmatter through as body', () => {
    const { front, body } = splitFront('Hello\nworld');
    expect(front).toBe('');
    expect(body).toBe('Hello\nworld');
    expect(joinFront(front, body)).toBe('Hello\nworld');
  });
});

describe('raw body preservation', () => {
  it('round-trips all fixtures through parse and serialize without calling the serializer', () => {
    const fail = () => {
      throw new Error('pristine nodes must serialize from raw');
    };
    for (const text of fixtures) {
      const { body } = splitFront(text);
      const doc = parseBody(body, schema);
      expect(serializeBody(doc, fail)).toBe(body);
    }
  });

  it('round-trips empty and whitespace-only bodies', () => {
    for (const body of ['', '\n', '\n\n\n']) {
      const doc = parseBody(body, schema);
      expect(serializeBody(doc, () => '')).toBe(body);
    }
  });

  it('keeps inline openui mentions inside fixture 005 out of top-level OpenUI nodes', () => {
    const nodes = bodyNodes(splitFront(f005).body);
    expect(nodes.filter((n) => n.name === 'openui')).toHaveLength(0);
    expect(f005.includes('```openui')).toBe(true);
    expect(serializeBody(parseBody(splitFront(f005).body, schema), () => '')).toBe(splitFront(f005).body);
  });

  it('parses top-level openui fences with closed and fence attributes', () => {
    const counts = [f006, f007, f008, f010].map((text) => {
      const openui = bodyNodes(splitFront(text).body).filter((n) => n.name === 'openui');
      expect(openui.length).toBeGreaterThan(0);
      for (const node of openui) {
        expect(node.attrs.fence).toBe('```');
        expect(node.attrs.info).toBe('openui');
        expect(node.attrs.closed).toBe(true);
        expect(typeof node.attrs.source).toBe('string');
      }
      return openui.length;
    });
    expect(counts).toEqual([1, 1, 1, 4]);
  });

  it('uses RawBlock for html, tables, and unclosed non-openui fences', () => {
    const html = '<div id="raw">raw</div>\n\nAfter';
    const htmlDoc = parseBody(html, schema);
    expect(htmlDoc.child(0).type.name).toBe('rawBlock');
    expect(htmlDoc.child(0).attrs.source).toContain('<div id="raw">raw</div>');
    expect(serializeBody(htmlDoc, () => '')).toBe(html);

    const table = '| A | B |\n| - | - |\n| 1 | 2 |\n\nAfter';
    const tableDoc = parseBody(table, schema);
    expect(tableDoc.child(0).type.name).toBe('rawBlock');
    expect(serializeBody(tableDoc, () => '')).toBe(table);

    const unclosed = '```ts\nconst x = 1;';
    const unclosedDoc = parseBody(unclosed, schema);
    expect(unclosedDoc.child(0).type.name).toBe('rawBlock');
    expect(serializeBody(unclosedDoc, () => '')).toBe(unclosed);
  });

  it('parses an unclosed openui fence as an OpenUI node with closed=false', () => {
    const body = 'Before\n\n```openui\nroot = MetricGrid([])';
    const doc = parseBody(body, schema);
    const openui = doc.child(1);
    expect(openui.type.name).toBe('openui');
    expect(openui.attrs.closed).toBe(false);
    expect(openui.attrs.source).toBe('root = MetricGrid([])');
    expect(serializeBody(doc, () => '')).toBe(body);
  });

  it('serializes edited RawBlock and OpenUI attrs rather than raw', () => {
    const editor = createEditor();
    try {
      const serialize = tiptapNodeSerializer(editor);
      const raw = editor.schema.nodes.rawBlock!.create({
        source: '<div>edited</div>',
        raw: null,
        before: '',
        tail: ''
      });
      expect(serialize(raw)).toBe('<div>edited</div>');

      const openui = editor.schema.nodes.openui!.create({
        fence: '````',
        info: 'openui title=x',
        source: 'root = MetricGrid([])',
        closed: true,
        raw: null,
        before: '',
        tail: ''
      });
      expect(serialize(openui)).toBe('````openui title=x\nroot = MetricGrid([])\n````');

      const streaming = editor.schema.nodes.openui!.create({
        fence: '~~~',
        info: 'openui',
        source: 'root = MetricGrid([',
        closed: false,
        raw: null,
        before: '',
        tail: ''
      });
      expect(serialize(streaming)).toBe('~~~openui\nroot = MetricGrid([');
      expect(streaming.attrs.closed).toBe(false);
    } finally {
      editor.destroy();
    }
  });
});

describe('raw clearing on edits', () => {
  const editor = createEditor();
  afterAll(() => editor.destroy());

  it('clears raw only on the touched node and re-emits untouched raw', () => {
    const body = 'First paragraph.\n\nSecond paragraph.\n\nThird paragraph.';
    setBody(editor, body);
    const firstSize = editor.state.doc.child(0).nodeSize;
    expect(editor.state.doc.child(1).attrs.raw).toBe('Second paragraph.');
    const insertAt = firstSize + 1 + 'Second paragraph.'.length;
    editor.view.dispatch(editor.state.tr.insertText('!!', insertAt));
    expect(editor.state.doc.child(0).attrs.raw).toBe('First paragraph.');
    expect(editor.state.doc.child(1).attrs.raw).toBeNull();
    expect(editor.state.doc.child(2).attrs.raw).toBe('Third paragraph.');
    const out = serializeBody(editor.state.doc, tiptapNodeSerializer(editor));
    expect(out).toBe('First paragraph.\n\nSecond paragraph.!!\n\nThird paragraph.');
  });

  it('changes only the edited block of fixture 006', () => {
    const { front, body } = splitFront(f006);
    setBody(editor, body);
    let target = -1;
    let pos = 0;
    editor.state.doc.forEach((node) => {
      const raw = typeof node.attrs.raw === 'string' ? node.attrs.raw : '';
      if (target < 0 && node.type.name === 'paragraph' && raw.includes('Right now these two look different')) {
        target = pos;
      }
      pos += node.nodeSize;
    });
    expect(target).toBeGreaterThanOrEqual(0);
    editor.view.dispatch(editor.state.tr.insertText('Changed: ', target + 1));
    const out = serializeBody(editor.state.doc, tiptapNodeSerializer(editor));
    expect(out).toBe(body.replace('Right now these two look different', 'Changed: Right now these two look different'));
  });
});
