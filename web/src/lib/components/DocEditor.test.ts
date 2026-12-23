import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MAX_IMAGE_BYTES } from '$lib/images';
import { splitFront } from '$lib/docs';
import { ISSUE_CONTEXT } from '$lib/openui/issueContext';
import f001 from '$lib/issueEditor/fixtures/001.md?raw';
import f002 from '$lib/issueEditor/fixtures/002.md?raw';
import f003 from '$lib/issueEditor/fixtures/003.md?raw';
import f004 from '$lib/issueEditor/fixtures/004.md?raw';
import f005 from '$lib/issueEditor/fixtures/005.md?raw';
import f006 from '$lib/issueEditor/fixtures/006.md?raw';
import f007 from '$lib/issueEditor/fixtures/007.md?raw';
import f008 from '$lib/issueEditor/fixtures/008.md?raw';
import f009 from '$lib/issueEditor/fixtures/009.md?raw';
import f010 from '$lib/issueEditor/fixtures/010.md?raw';
import DocEditor from './DocEditor.svelte';

const fixtures = [f001, f002, f003, f004, f005, f006, f007, f008, f009, f010];

type EditorApi = { insertText(text: string): void };

async function mountEditor(props: Record<string, unknown>) {
  const view = render(DocEditor, { props } as never);
  await waitFor(() => expect(view.container.querySelector('.ProseMirror')).toBeTruthy());
  return { view, dom: view.container.querySelector('.ProseMirror') as HTMLElement };
}

function png(name: string, type = 'image/png', size?: number): File {
  const file = new File(['pixels'], name, { type });
  if (size !== undefined) Object.defineProperty(file, 'size', { value: size });
  return file;
}

function dispatchPaste(dom: HTMLElement, files: File[], text = '', html = '') {
  const event = new Event('paste', { bubbles: true, cancelable: true });
  const types = files.length ? ['Files'] : html ? ['text/html', 'text/plain'] : ['text/plain'];
  Object.defineProperty(event, 'clipboardData', {
    value: {
      files,
      items: files.map((file) => ({ kind: 'file', getAsFile: () => file })),
      types,
      getData: (type: string) => {
        if (type === 'text/html') return html;
        return type === 'text/plain' || type === 'Text' ? text : '';
      }
    }
  });
  dom.dispatchEvent(event);
}

beforeEach(() => {
  Element.prototype.animate = vi.fn(() => ({
    cancel() {},
    finished: Promise.resolve(),
    onfinish: null,
    currentTime: 0
  })) as never;
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('DocEditor fixtures and sync', () => {
  it('mounts every fixture without emitting onchange', async () => {
    for (const text of fixtures) {
      const onchange = vi.fn();
      const value = splitFront(text).body;
      const view = render(DocEditor, { value, onchange });
      await waitFor(() => expect(view.container.querySelector('.ProseMirror')).toBeTruthy());
      expect(onchange).not.toHaveBeenCalled();
      view.unmount();
    }
  });

  it('emits edited body and resets only on external unfocused value changes', async () => {
    const onchange = vi.fn();
    const initial = 'First paragraph.\n\nSecond paragraph.';
    const { view, dom } = await mountEditor({ value: initial, onchange });
    expect(onchange).not.toHaveBeenCalled();
    (view.component as unknown as EditorApi).insertText('Hello ');
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    const emitted = onchange.mock.calls[0][0] as string;
    expect(emitted).toBe('First paragraph.\n\nSecond paragraph.Hello ');
    await view.rerender({ value: emitted, onchange });
    expect(onchange).toHaveBeenCalledTimes(1);
    expect(dom.textContent).toContain('Second paragraph.Hello');

    await view.rerender({ value: 'Replacement paragraph.', onchange });
    await waitFor(() => expect(dom.textContent).toContain('Replacement paragraph.'));
    expect(onchange).toHaveBeenCalledTimes(1);
    expect(dom.textContent).not.toContain('First paragraph.');

    dom.focus();
    await waitFor(() => expect(document.activeElement).toBe(dom));
    await view.rerender({ value: 'Focused replacement.', onchange });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(dom.textContent).not.toContain('Focused replacement.');
    fireEvent.blur(dom);
    await waitFor(() => expect(dom.textContent).toContain('Focused replacement.'));
    expect(onchange).toHaveBeenCalledTimes(1);
  });
});

describe('DocEditor raw blocks and OpenUI', () => {
  it('edits a raw HTML block through its source textarea only', async () => {
    const onchange = vi.fn();
    const value = 'Before\n\n<div id="raw">raw</div>\n\nAfter';
    const { view, dom } = await mountEditor({ value, onchange });
    expect(dom.querySelector('[data-testid="raw-block"]')).toBeTruthy();
    expect(dom.querySelector('#raw')?.textContent).toBe('raw');
    const block = dom.querySelector('[data-testid="raw-block"]') as HTMLElement;
    await fireEvent.click(block.querySelector('button') as HTMLButtonElement);
    const textarea = block.querySelector('[data-testid="raw-block-source"]') as HTMLTextAreaElement;
    const source = textarea.value.replace('>raw<', '>edited<');
    await fireEvent.input(textarea, { target: { value: source } });
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    expect(onchange.mock.calls[0][0]).toBe('Before\n\n<div id="raw">edited</div>\n\nAfter');
    expect(dom.querySelector('#raw')?.textContent).toBe('edited');
  });

  it('sanitizes HTML inside a raw block preview', async () => {
    const value = 'Before\n\n<div id="unsafe"><img src="x" onerror="alert(1)"></div>\n\nAfter';
    const { dom } = await mountEditor({ value });
    const raw = dom.querySelector('[data-testid="raw-block"]');
    expect(raw?.querySelector('img')?.getAttribute('onerror')).toBeNull();
  });

  it('renders an OpenUI node through the issue library and routes actions', async () => {
    const onaction = vi.fn();
    const value = 'Before\n\n```openui\nroot = ActionBar([{label: "Run", prompt: "Grill answers: yes"}])\n```\n\nAfter';
    const { dom } = await mountEditor({ value, onaction });
    expect(dom.querySelector('[data-testid="openui-node"]')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Run' }));
    expect(onaction).toHaveBeenCalledWith('Grill answers: yes');
  });

  it('edits OpenUI source and keeps surrounding blocks unchanged', async () => {
    const onchange = vi.fn();
    const value = 'Before\n\n```openui\nroot = MetricGrid([{label: "Saved", value: "42%"}])\n```\n\nAfter';
    const { dom } = await mountEditor({ value, onchange });
    const node = dom.querySelector('[data-testid="openui-node"]') as HTMLElement;
    await fireEvent.click(node.querySelector('button') as HTMLButtonElement);
    const textarea = node.querySelector('[aria-label="OpenUI source"]') as HTMLTextAreaElement;
    const nextSource = 'root = MetricGrid([{label: "Changed", value: "7%"}])';
    await fireEvent.input(textarea, { target: { value: nextSource } });
    await waitFor(() => expect(onchange).toHaveBeenCalledTimes(1));
    expect(onchange.mock.calls[0][0]).toBe(`Before\n\n\`\`\`openui\n${nextSource}\n\`\`\`\n\nAfter`);
  });

  it('passes Issue context into the mounted Board component', async () => {
    const fetchMock = vi.fn(async () => ({
      ok: true,
      status: 200,
      json: async () => ({ boards: [{ id: 'b1', title: 'Board One' }] })
    }));
    vi.stubGlobal('fetch', fetchMock);
    const context = new Map([
      [ISSUE_CONTEXT, { projectId: 'proj-7', wickslateEnabled: true, openEditor: null }]
    ]);
    const value = '```openui\nroot = Board("page-one", "b1")\n```';
    await mountEditor({ value, context });
    await waitFor(() =>
      expect(fetchMock).toHaveBeenCalledWith(
        '/ext/wickslate/api/projects/proj-7/pages/page-one',
        expect.anything()
      )
    );
    expect(await screen.findByText('Board One')).toBeTruthy();
  });
});

describe('DocEditor images', () => {
  it('renders fixture images with resolveSrc while storing relative paths', async () => {
    const resolveSrc = vi.fn((path: string) => `file:///base/${path}`);
    const { dom } = await mountEditor({ value: splitFront(f006).body, resolveSrc });
    const img = dom.querySelector('img[data-image-path]') as HTMLImageElement;
    expect(img).toBeTruthy();
    expect(img.dataset.imagePath).toBe('attachments/133832.png');
    expect(img.getAttribute('src')).toBe('file:///base/attachments/133832.png');
    expect(resolveSrc).toHaveBeenCalledWith('attachments/133832.png');
  });

  it('uploads dropped images sequentially and inserts markdown image nodes', async () => {
    const onchange = vi.fn();
    const onerror = vi.fn();
    let releaseFirst!: (path: string) => void;
    const upload = vi
      .fn()
      .mockImplementationOnce(() => new Promise<string>((resolve) => (releaseFirst = resolve)))
      .mockResolvedValueOnce('attachments/renamed-two.jpg');
    const resolveSrc = vi.fn((path: string) => `file:///base/${path}`);
    const { dom } = await mountEditor({
      value: 'Intro',
      onchange,
      onerror,
      upload,
      resolveSrc
    });
    const first = png('one.png');
    const second = png('two.jpg', 'image/jpeg');
    const paragraph = dom.querySelector('p') as HTMLElement;
    const rect = {
      x: 0,
      y: 0,
      top: 0,
      left: 0,
      right: 200,
      bottom: 100,
      width: 200,
      height: 100,
      toJSON: () => ({})
    } as DOMRect;
    dom.getBoundingClientRect = () => rect;
    paragraph.getBoundingClientRect = () => rect;
    paragraph.getClientRects = () => [rect] as unknown as DOMRectList;
    vi.spyOn(document, 'elementFromPoint').mockReturnValue(paragraph);
    await fireEvent.drop(dom, {
      clientX: 1,
      clientY: 1,
      dataTransfer: { files: [first, second], getData: () => '' }
    });
    await waitFor(() => expect(upload).toHaveBeenCalledTimes(1));
    expect(upload.mock.calls.length).toBe(1);
    expect(upload.mock.calls[0][0]).toBe(first);
    releaseFirst('attachments/renamed-one.png');
    await waitFor(() => expect(upload).toHaveBeenCalledTimes(2));
    expect(upload.mock.calls[1][0]).toBe(second);
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const output = onchange.mock.calls.at(-1)?.[0] as string;
    expect(output).toContain('![renamed-one](attachments/renamed-one.png)');
    expect(output).toContain('![renamed-two](attachments/renamed-two.jpg)');
    expect(onerror).not.toHaveBeenCalled();
    const imgs = [...dom.querySelectorAll('img[data-image-path]')] as HTMLImageElement[];
    expect(imgs.map((img) => img.dataset.imagePath)).toEqual([
      'attachments/renamed-one.png',
      'attachments/renamed-two.jpg'
    ]);
    expect(imgs.map((img) => img.getAttribute('src'))).toEqual([
      'file:///base/attachments/renamed-one.png',
      'file:///base/attachments/renamed-two.jpg'
    ]);
  });

  it('uploads a pasted image and leaves a pasted text-only event alone', async () => {
    const onchange = vi.fn();
    const onerror = vi.fn();
    const upload = vi.fn(async () => 'attachments/pasted.png');
    const { dom } = await mountEditor({ value: 'Intro', onchange, onerror, upload });
    dispatchPaste(dom, [png('shot.png')]);
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    expect(upload).toHaveBeenCalledTimes(1);
    expect(onchange.mock.calls.at(-1)?.[0]).toContain('![pasted](attachments/pasted.png)');

    dispatchPaste(dom, [], 'plain text');
    await waitFor(() => expect(dom.textContent).toContain('plain text'));
    expect(upload).toHaveBeenCalledTimes(1);
    expect(onerror).not.toHaveBeenCalled();
  });

  it('rejects unsupported and oversize files before upload and reports upload errors', async () => {
    const onerror = vi.fn();
    const upload = vi.fn(async () => 'attachments/never.png');
    const { dom } = await mountEditor({ value: 'Intro', onerror, upload });
    dispatchPaste(dom, [png('notes.pdf', 'application/pdf')]);
    await waitFor(() =>
      expect(onerror).toHaveBeenCalledWith('Only PNG, JPEG, WebP and GIF images are supported.')
    );
    expect(upload).not.toHaveBeenCalled();

    dispatchPaste(dom, [png('huge.png', 'image/png', MAX_IMAGE_BYTES + 1)]);
    await waitFor(() => expect(onerror).toHaveBeenCalledWith('Image is too large (max 10 MiB).'));
    expect(upload).not.toHaveBeenCalled();

    upload.mockRejectedValueOnce(new Error('Upload failed'));
    dispatchPaste(dom, [png('ok.png')]);
    await waitFor(() => expect(onerror).toHaveBeenCalledWith('Upload failed'));
  });

  it('strips scripts, event handlers and javascript links from pasted HTML', async () => {
    const onchange = vi.fn();
    const { dom } = await mountEditor({ value: 'Intro', onchange });
    const html = [
      '<script>window.__pwned = 1</script>',
      '<p>Pasted <strong>safe</strong> text ',
      '<img src="x" onerror="window.__pwned = 2"> ',
      '<a href="javascript:alert(1)">bad link</a></p>'
    ].join('');
    dispatchPaste(dom, [], 'Pasted safe text bad link', html);
    await waitFor(() => expect(dom.textContent).toContain('Pasted'));
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    const output = onchange.mock.calls.at(-1)?.[0] as string;
    expect(dom.querySelector('script')).toBeNull();
    expect(dom.querySelector('[onerror]')).toBeNull();
    expect(dom.querySelector('a[href^="javascript:"]')).toBeNull();
    expect(dom.innerHTML).not.toContain('<script');
    expect(dom.innerHTML).not.toContain('javascript:');
    expect(output).not.toContain('<script');
    expect(output).not.toContain('onerror');
    expect(output).not.toContain('javascript:');
  });

  it('cancels the pending upload save when upload returns no path or the editor is gone', async () => {
    const onchange = vi.fn();
    const onuploadcancel = vi.fn();
    const upload = vi.fn(async () => '');
    const { view, dom } = await mountEditor({ value: 'Intro', onchange, upload, onuploadcancel });
    dispatchPaste(dom, [png('empty.png')]);
    await waitFor(() => expect(onuploadcancel).toHaveBeenCalledTimes(1));
    expect(onchange).not.toHaveBeenCalled();
    expect(dom.querySelector('img[data-image-path]')).toBeNull();

    let release!: (path: string) => void;
    upload.mockImplementationOnce(() => new Promise<string>((resolve) => (release = resolve)));
    dispatchPaste(dom, [png('late.png')]);
    await waitFor(() => expect(upload).toHaveBeenCalledTimes(2));
    view.unmount();
    release('attachments/late.png');
    await waitFor(() => expect(onuploadcancel).toHaveBeenCalledTimes(2));
    expect(onchange).not.toHaveBeenCalled();
  });


  it('shows non-blocking template diagnostics and clears them when required sections are present', async () => {
    const onchange = vi.fn();
    const { view } = await mountEditor({ value: 'Body only.', template: 'decisions', onchange });
    const diagnostics = await screen.findByTestId('doc-template-diagnostics');
    expect(diagnostics.getAttribute('role')).toBe('status');
    expect(diagnostics.textContent).toContain('Missing required section "## Problem".');
    expect(diagnostics.textContent).toContain('Missing required section "## Facts".');
    expect(diagnostics.textContent).toContain('Missing required section "## Decisions".');
    expect(diagnostics.textContent).toContain('Missing required section "## Open questions".');
    (view.component as unknown as EditorApi).insertText('Edit ');
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    expect(screen.getByTestId('doc-template-diagnostics')).toBeTruthy();

    await view.rerender({
      value: '## Problem\n\nA\n\n## Facts\n\nB\n\n## Decisions\n\nC\n\n## Open questions\n\nD',
      template: 'decisions',
      onchange
    });
    await waitFor(() => expect(screen.queryByTestId('doc-template-diagnostics')).toBeNull());
  });

  it('warns about disallowed OpenUI components', async () => {
    const value = [
      '## Problem',
      '',
      '## Facts',
      '',
      '## Decisions',
      '',
      '## Open questions',
      '',
      '```openui',
      'root = BarChart([])',
      '```'
    ].join('\n');
    await mountEditor({ value, template: 'decisions' });
    expect((await screen.findByTestId('doc-template-diagnostics')).textContent).toContain(
      'Component BarChart is not allowed in decisions docs.'
    );
  });
});
