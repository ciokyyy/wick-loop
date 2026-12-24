import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import DocsPanel from './DocsPanel.svelte';
import { fixText } from '$lib/docs';
import type { DocDto, DocSummaryDto, PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';

vi.setConfig({ testTimeout: 15000 });

const mocks = vi.hoisted(() => ({
  docs: vi.fn(),
  doc: vi.fn(),
  createDoc: vi.fn(),
  saveDoc: vi.fn(),
  attachDocImage: vi.fn(),
  moveDoc: vi.fn(),
  setDocTracking: vi.fn(),
  ignoreFixPreview: vi.fn(),
  applyIgnoreFix: vi.fn(),
  insertIntoComposer: vi.fn(),
  transcribe: vi.fn()
}));

vi.mock('$lib/api', () => ({
  api: {
    docs: mocks.docs,
    doc: mocks.doc,
    createDoc: mocks.createDoc,
    saveDoc: mocks.saveDoc,
    attachDocImage: mocks.attachDocImage,
    moveDoc: mocks.moveDoc,
    setDocTracking: mocks.setDocTracking,
    ignoreFixPreview: mocks.ignoreFixPreview,
    applyIgnoreFix: mocks.applyIgnoreFix,
    transcribe: mocks.transcribe
  },
  sessionFileBase: (id: string) => `/api/sessions/${id}/file`
}));
vi.mock('$lib/composerInsert.svelte', () => ({ insertIntoComposer: mocks.insertIntoComposer }));

const summary: DocSummaryDto = {
  path: '.wick/docs/specs/demo/issues/01-first/issue.md',
  title: 'Broken thing',
  kind: 'issue',
  status: 'open',
  resolution: null,
  spec: 'demo',
  local: false,
  trackingManaged: true,
  ignored: false
};
const detail: DocDto = {
  ...summary,
  text: '---\ntitle: Broken thing\nstatus: open\n---\n\n# Broken thing\n\nDetails here.',
  version: 'v1'
};

function setup(extra: Record<string, unknown> = {}) {
  return render(DocsPanel, { sessionId: 's1', projectId: 'p1', ...extra });
}

async function waitForEditor(container: ParentNode = document) {
  await waitFor(() => expect(container.querySelector('.ProseMirror')).toBeTruthy(), { timeout: 15000 });
  return container.querySelector('.ProseMirror') as HTMLElement;
}

async function openDoc(extra: Record<string, unknown> = {}) {
  setup(extra);
  const row = await screen.findByRole('button', { name: /Broken thing/ });
  await fireEvent.click(row);
  return waitForEditor();
}

async function openSource(extra: Record<string, unknown> = {}) {
  await openDoc(extra);
  await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
  return screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
}

async function openNew(extra: Record<string, unknown> = {}) {
  const view = setup(extra);
  await fireEvent.click(await screen.findByRole('button', { name: 'New' }));
  const editor = await waitForEditor(view.container);
  return { view, editor };
}

function dispatchPaste(dom: HTMLElement, files: File[] = [], text = '') {
  const event = new Event('paste', { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'clipboardData', {
    value: {
      files,
      items: files.map((file) => ({ kind: 'file', getAsFile: () => file })),
      types: files.length ? ['Files'] : ['text/plain'],
      getData: (type: string) => (type === 'text/plain' || type === 'Text' ? text : '')
    }
  });
  dom.dispatchEvent(event);
}
function png(name: string, type = 'image/png'): File {
  return new File(['pixels'], name, { type });
}
beforeEach(() => {
  for (const fn of Object.values(mocks)) fn.mockReset();
  mocks.docs.mockResolvedValue([summary]);
  mocks.doc.mockResolvedValue(detail);
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('DocsPanel', () => {
  it('groups docs into Specs, loose Issues, ADRs, Guides, and Repo Docs with canonical badges', async () => {
    const entries: DocSummaryDto[] = [
      { ...summary, path: '.wick/docs/specs/demo/decisions.md', title: 'Decisions demo', kind: 'decisions' },
      { ...summary, status: 'waiting-approval', resolution: null },
      {
        ...summary,
        path: '.wick/docs/specs/demo/issues/02-done/issue.md',
        title: 'Accepted thing',
        status: 'accepted',
        resolution: null
      },
      { ...summary, path: '.wick/docs/issues/0002-loose/issue.md', title: 'Loose issue', spec: null },
      { ...summary, path: '.wick/docs/adr/0001-choice.md', title: 'ADR choice', kind: 'adr', spec: undefined },
      { ...summary, path: '.wick/docs/guides/docs.md', title: 'Docs guide', kind: 'guide', spec: undefined },
      { ...summary, path: 'README.md', title: 'README', kind: 'repo', spec: undefined }
    ];
    mocks.docs.mockResolvedValue(entries);
    setup();
    expect(await screen.findByRole('heading', { name: 'Docs' })).toBeTruthy();
    expect(await screen.findByText('7 docs')).toBeTruthy();
    for (const section of ['Specs', 'Issues', 'ADRs', 'Guides', 'Repo Docs']) {
      expect(screen.getByRole('region', { name: section })).toBeTruthy();
    }
    const specs = screen.getByRole('region', { name: 'Specs' });
    expect(within(specs).getByText('demo')).toBeTruthy();
    const waiting = screen.getByRole('button', { name: /Broken thing/ });
    const badge = within(waiting).getByTestId('doc-status-badge');
    expect(badge.textContent?.trim()).toBe('in-progress');
    expect(badge.getAttribute('data-status')).toBe('in-progress');
    const accepted = screen.getByRole('button', { name: /Accepted thing/ });
    expect(within(accepted).getByTestId('doc-status-badge').textContent?.trim()).toBe('done');
    expect(within(accepted).getByTestId('doc-resolution-badge').textContent?.trim()).toBe('accepted');
    expect(within(specs).queryByText('Loose issue')).toBeNull();
    expect(within(screen.getByRole('region', { name: 'Issues' })).getByText('Loose issue')).toBeTruthy();
  });

  it('renders markdown in the editor and edits the whole text through Source', async () => {
    mocks.doc.mockResolvedValue({ ...detail, text: '---\ntitle: Broken thing\nstatus: open\n---\n# Heading\n\nSome **bold** text.' });
    await openDoc();
    expect(screen.getByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Preview' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
    expect(textarea.value).toBe('---\ntitle: Broken thing\nstatus: open\n---\n# Heading\n\nSome **bold** text.');
    mocks.saveDoc.mockResolvedValue({
      ...detail,
      text: '---\ntitle: Broken thing\nstatus: open\n---\n\n# Edited',
      version: 'v2'
    });
    await fireEvent.input(textarea, { target: { value: '---\ntitle: Broken thing\nstatus: open\n---\n\n# Edited' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.saveDoc).toHaveBeenCalledWith('p1', {
        path: detail.path,
        text: '---\ntitle: Broken thing\nstatus: open\n---\n\n# Edited',
        baseVersion: 'v1'
      })
    );
  });

  it('keeps unsaved edits through a poll that changed the file', async () => {
    const editor = await openDoc();
    dispatchPaste(editor, [], 'local change');
    await waitFor(() => expect(editor.textContent).toContain('local change'));
    mocks.doc.mockResolvedValue({ ...detail, text: 'changed on disk', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(await screen.findByText('Changed on disk')).toBeTruthy();
    expect((document.querySelector('.ProseMirror') as HTMLElement).textContent).toContain('local change');
    expect(mocks.doc.mock.calls.length).toBeGreaterThan(1);
  });

  it('shows both conflict actions on 409 and Overwrite sends force', async () => {
    const textarea = await openSource();
    await fireEvent.input(textarea, { target: { value: '---\ntitle: Broken thing\nstatus: open\n---\n\nmy version' } });
    mocks.saveDoc.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(textarea.value).toBe('---\ntitle: Broken thing\nstatus: open\n---\n\nmy version');
    mocks.saveDoc.mockResolvedValueOnce({ ...detail, text: 'my version', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(2));
    expect(mocks.saveDoc.mock.calls[1][0]).toBe('p1');
    expect(mocks.saveDoc.mock.calls[1][1]).toMatchObject({
      path: detail.path,
      text: '---\ntitle: Broken thing\nstatus: open\n---\n\nmy version',
      baseVersion: 'v1',
      force: true
    });
  });

  it('Fix inserts the fix prompt into the composer for its Session', async () => {
    await openDoc();
    await fireEvent.click(screen.getByRole('button', { name: 'Fix' }));
    expect(mocks.insertIntoComposer).toHaveBeenCalledWith('s1', fixText(detail.path));
  });

  it('creates a new decision doc with template, spec, title, and body', async () => {
    const { editor } = await openNew();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'decisions' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Spec slug' }), { target: { value: 'demo' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Fresh doc' } });
    dispatchPaste(editor, [], 'Body text');
    await waitFor(() => expect(editor.textContent).toContain('Body text'));
    mocks.createDoc.mockResolvedValueOnce({
      ...detail,
      path: '.wick/docs/specs/demo/decisions.md',
      title: 'Fresh doc',
      kind: 'decisions',
      text: 'Body text'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createDoc).toHaveBeenCalledWith('p1', {
        template: 'decisions',
        title: 'Fresh doc',
        spec: 'demo',
        body: 'Body text'
      })
    );
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    expect(screen.queryByRole('textbox', { name: 'Doc title' })).toBeNull();
  });

  it('creates an ADR without a spec field and requires a title', async () => {
    await openNew();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'adr' } });
    expect(screen.queryByRole('textbox', { name: 'Spec slug' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Title is required.')).toBeTruthy();
    expect(mocks.createDoc).not.toHaveBeenCalled();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Choose A' } });
    mocks.createDoc.mockResolvedValueOnce({ ...detail, path: '.wick/docs/adr/0001-choose-a.md', title: 'Choose A', kind: 'adr', text: '' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.createDoc).toHaveBeenCalledWith('p1', { template: 'adr', title: 'Choose A' }));
  });

  it('requires a spec slug before creating decision or design docs', async () => {
    await openNew();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'decisions' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Fresh decision' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Spec is required.')).toBeTruthy();
    expect(mocks.createDoc).not.toHaveBeenCalled();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'design' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('Spec is required.')).toBeTruthy();
    expect(mocks.createDoc).not.toHaveBeenCalled();
  });

  it('shows canonical detail badge and Accept rewrites waiting-approval to done with accepted resolution', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      resolution: null,
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.doc.mockResolvedValue(waiting);
    const textarea = await openSource();
    expect(screen.getByTestId('doc-status-badge').textContent?.trim()).toBe('in-progress');
    expect(textarea.value).toContain('status: waiting-approval');
    mocks.saveDoc.mockImplementationOnce(async (_pid: string, body: { text: string }) => ({
      ...waiting,
      status: 'done',
      resolution: 'accepted',
      text: body.text,
      version: 'v2'
    }));
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1));
    expect(mocks.saveDoc).toHaveBeenCalledWith('p1', {
      path: detail.path,
      text: '---\ntitle: Broken thing\nstatus: done\nresolution: accepted\n---\n\n## Report\n\nBody\n',
      baseVersion: 'v1'
    });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull());
    expect(screen.getByTestId('doc-status-badge').textContent?.trim()).toBe('done');
    expect(screen.getByTestId('doc-resolution-badge').textContent?.trim()).toBe('accepted');
  });

  it('resolves attachment images in existing doc previews and uploads pasted files to docs', async () => {
    mocks.doc.mockResolvedValue({ ...detail, text: '![shot](attachments/shot.png)' });
    const editor = await openDoc();
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/docs/specs/demo/issues/01-first/attachments/shot.png');


    expect(img.dataset.imagePath).toBe('attachments/shot.png');
    mocks.attachDocImage.mockResolvedValueOnce({ path: 'attachments/new.png' });
    mocks.saveDoc.mockImplementationOnce(async (_pid: string, body: { text: string; baseVersion: string }) => ({
      ...detail,
      text: body.text,
      version: 'v2'
    }));
    const file = new File(['pixels'], 'new.png', { type: 'image/png' });
    dispatchPaste(editor, [file]);
    await waitFor(() => expect(mocks.attachDocImage).toHaveBeenCalledTimes(1));
    expect(mocks.attachDocImage).toHaveBeenCalledWith(
      'p1',
      expect.objectContaining({ path: detail.path, name: 'new.png', imageBase64: expect.any(String) })
    );
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1));
    const saved = mocks.saveDoc.mock.calls[0][1] as { text: string; baseVersion: string };
    expect(saved.text).toContain('![new](attachments/new.png)');
    expect(saved.baseVersion).toBe('v1');
  });

  it('opens a new form with no status badge and hides spec for repo templates', async () => {
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: 'New' }));
    expect(screen.getByRole('textbox', { name: 'Doc title' })).toBeTruthy();
    expect(screen.queryByTestId('doc-status-badge')).toBeNull();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'guide' } });
    expect(screen.queryByRole('textbox', { name: 'Spec slug' })).toBeNull();
  });
});

describe('DocsPanel editing and uploads', () => {
  it('creates a new issue doc on first Save', async () => {
    const { editor } = await openNew();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Fresh issue' } });
    dispatchPaste(editor, [], 'Body text');
    await waitFor(() => expect(editor.textContent).toContain('Body text'));
    mocks.createDoc.mockResolvedValueOnce({
      ...detail,
      path: '.wick/docs/issues/002-fresh-issue/issue.md',
      spec: null,
      title: 'Fresh issue',
      status: 'open',
      text: 'Body text',
      version: 'v1'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createDoc).toHaveBeenCalledWith('p1', { template: 'issue', title: 'Fresh issue', body: 'Body text' })
    );
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    expect(screen.queryByRole('textbox', { name: 'Doc title' })).toBeNull();
  });

  it('keeps Save and Fix disabled while saving and does not create duplicates', async () => {
    let resolveCreated!: (value: typeof detail) => void;
    const pending = new Promise<typeof detail>((resolve) => {
      resolveCreated = resolve;
    });
    mocks.createDoc.mockReturnValueOnce(pending);
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Once' } });
    const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    await Promise.all([fireEvent.click(save), fireEvent.click(save)]);
    expect(mocks.createDoc).toHaveBeenCalledTimes(1);
    expect(save.disabled).toBe(true);
    expect(save.className).toContain('disabled:bg-surface-2');
    expect(save.className).toContain('disabled:text-fg-disabled');
    expect(save.className).toContain('disabled:shadow-none');
    expect(save.className).not.toContain('disabled:opacity-50');
    expect((screen.getByRole('button', { name: 'Fix' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Attach image' })).toBeNull();
    resolveCreated({
      ...detail,
      path: '.wick/docs/issues/002-once/issue.md',
      spec: null,
      title: 'Once',
      text: '',
      version: 'v1'
    });
    await waitFor(() => expect(save.disabled).toBe(false));
  });

  it('Reload discards local edits and loads the disk version', async () => {
    const textarea = await openSource();
    await fireEvent.input(textarea, { target: { value: 'my version' } });
    mocks.saveDoc.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await screen.findByRole('button', { name: 'Reload (discard mine)' });
    mocks.doc.mockResolvedValueOnce({ ...detail, text: 'disk version', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Reload (discard mine)' }));
    await waitFor(() => expect(textarea.value).toBe('disk version'));
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('leaves attachment links untouched in a new doc until it is saved', async () => {
    await openNew();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc text' }), {
      target: { value: '![shot](attachments/shot.png)' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toBe('attachments/shot.png');
  });

  it('creates on first pasted image and saves the inserted image line', async () => {
    const { editor } = await openNew();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'New with shot' } });
    dispatchPaste(editor, [], 'Body');
    await waitFor(() => expect(editor.textContent).toContain('Body'));
    const created = {
      ...detail,
      path: '.wick/docs/specs/demo/issues/02-shot/issue.md',
      title: 'New with shot',
      status: 'open',
      text: 'Body',
      version: 'v1'
    };
    mocks.createDoc.mockResolvedValueOnce(created);
    mocks.attachDocImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveDoc.mockImplementationOnce(async (_projectId: string, body: { text: string }) => ({
      ...created,
      text: body.text,
      version: 'v2'
    }));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1), { timeout: 10000 });
    expect(mocks.createDoc).toHaveBeenCalledWith('p1', { template: 'issue', title: 'New with shot', body: 'Body' });
    expect(mocks.attachDocImage).toHaveBeenCalledWith(
      'p1',
      expect.objectContaining({ path: created.path, name: 'shot.jpg', imageBase64: expect.any(String) })
    );
    expect(mocks.saveDoc).toHaveBeenCalledWith(
      'p1',
      expect.objectContaining({
        path: created.path,
        text: expect.stringContaining('![shot](attachments/shot.png)'),
        baseVersion: 'v1'
      })
    );
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/docs/specs/demo/issues/02-shot/attachments/shot.png');
  });

  it('shows upload save failures and retries without uploading twice', async () => {
    const editor = await openDoc();
    mocks.attachDocImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveDoc.mockRejectedValueOnce(new Error('500 save failed'));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    expect(await screen.findByText('500 save failed', {}, { timeout: 10000 })).toBeTruthy();
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/docs/specs/demo/issues/01-first/attachments/shot.png');
    const failed = mocks.saveDoc.mock.calls[0][1] as { text: string };
    expect(failed.text).toContain('![shot](attachments/shot.png)');
    mocks.saveDoc.mockResolvedValueOnce({ ...detail, text: failed.text, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(2));
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('500 save failed')).toBeNull();
  });

  it('shows the conflict bar when an upload save hits a 409 without uploading twice', async () => {
    const editor = await openDoc();
    mocks.attachDocImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveDoc.mockRejectedValueOnce(new Error('409 conflict'));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
    const failed = mocks.saveDoc.mock.calls[0][1] as { text: string };
    expect(failed.text).toContain('![shot](attachments/shot.png)');
    mocks.saveDoc.mockResolvedValueOnce({ ...detail, text: failed.text, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(2));
    expect(mocks.saveDoc.mock.calls[1][1]).toMatchObject({ text: failed.text, force: true });
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('waits for an in-flight manual save before saving the pasted image line', async () => {
    const editor = await openDoc();
    let releaseManual!: (value: typeof detail) => void;
    const manual = new Promise<typeof detail>((resolve) => {
      releaseManual = resolve;
    });
    mocks.saveDoc.mockReturnValueOnce(manual);
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1));
    mocks.attachDocImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.attachDocImage).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(editor.querySelector('img[data-image-path]')).toBeTruthy());
    mocks.saveDoc.mockImplementationOnce(async (_pid: string, body: { text: string }) => ({
      ...detail,
      text: body.text,
      version: 'v3'
    }));
    releaseManual({ ...detail, version: 'v2' });
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(2));
    const second = mocks.saveDoc.mock.calls[1][1] as { text: string; baseVersion: string };
    expect(second.text).toContain('![shot](attachments/shot.png)');
    expect(second.baseVersion).toBe('v2');
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
    expect(editor.querySelector('img[data-image-path]')).toBeTruthy();
  });

  it('does not leave a pending upload save when the editor closes before upload finishes', async () => {
    const editor = await openDoc();
    let releaseAttach!: (value: { path: string }) => void;
    mocks.attachDocImage.mockReturnValueOnce(
      new Promise<{ path: string }>((resolve) => {
        releaseAttach = resolve;
      })
    );
    mocks.saveDoc.mockResolvedValue({ ...detail, version: 'v2' });
    dispatchPaste(editor, [png('late.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.attachDocImage).toHaveBeenCalledTimes(1));
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    releaseAttach({ path: 'attachments/late.png' });
    await new Promise((resolve) => setTimeout(resolve, 20));
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const editor2 = await waitForEditor();
    dispatchPaste(editor2, [], 'fresh edit');
    await waitFor(() => expect(editor2.textContent).toContain('fresh edit'));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    expect(mocks.attachDocImage).toHaveBeenCalledTimes(1);
  });

  it('requires a title before uploading an image on a new doc', async () => {
    const { editor } = await openNew();
    dispatchPaste(editor, [png('shot.png')]);
    expect(await screen.findByText('Add a title first')).toBeTruthy();
    expect(mocks.createDoc).not.toHaveBeenCalled();
    expect(mocks.attachDocImage).not.toHaveBeenCalled();
  });

  it('requires a spec slug before uploading an image into a new decision doc', async () => {
    const { editor } = await openNew();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Doc template' }), { target: { value: 'decisions' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Fresh decision' } });
    dispatchPaste(editor, [png('shot.png')]);
    expect(await screen.findByText('Add a spec first')).toBeTruthy();
    expect(mocks.createDoc).not.toHaveBeenCalled();
    expect(mocks.attachDocImage).not.toHaveBeenCalled();
  });

  it('hands Back to the panel host and asks before discarding unsaved edits', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    let back: (() => boolean) | null = null;
    const editor = await openDoc({
      registerback: (handler: (() => boolean) | null) => {
        back = handler;
      }
    });
    expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
    expect(back).toBeTypeOf('function');
    dispatchPaste(editor, [], 'unsaved draft');
    await waitFor(() => expect(editor.textContent).toContain('unsaved draft'));
    expect(back!()).toBe(true);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('doc-editor')).toBeTruthy();
    expect(editor.textContent).toContain('unsaved draft');
    confirm.mockReturnValue(true);
    expect(back!()).toBe(true);
    await waitFor(() => expect(screen.getByRole('button', { name: 'New' })).toBeTruthy());
    expect(back!()).toBe(false);
    confirm.mockRestore();
  });

  it('shows the status badge in detail and no Accept for open docs', async () => {
    await openDoc();
    expect(screen.getByTestId('doc-status-badge').textContent?.trim()).toBe('open');
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
  });

  it('keeps the standard conflict recovery UI when Accept hits a 409', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      resolution: null,
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.doc.mockResolvedValue(waiting);
    const textarea = await openSource();
    mocks.saveDoc.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(textarea.value).toContain('status: waiting-approval');
    expect(textarea.value).not.toContain('status: done');
    expect(textarea.value).not.toContain('resolution: accepted');
    expect(textarea.value).toContain('Body');
  });

  it('restores the pre-accept text when Accept fails without a conflict', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      resolution: null,
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.doc.mockResolvedValue(waiting);
    const textarea = await openSource();
    await fireEvent.input(textarea, { target: { value: waiting.text.replace('Body', 'My edit') } });
    mocks.saveDoc.mockRejectedValueOnce(new Error('500 save failed'));
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByText('500 save failed')).toBeTruthy();
    expect(textarea.value).toContain('status: waiting-approval');
    expect(textarea.value).toContain('My edit');
    expect(textarea.value).not.toContain('status: done');
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('refuses to accept a doc without frontmatter', async () => {
    mocks.doc.mockResolvedValue({
      ...detail,
      status: 'waiting-approval',
      resolution: null,
      text: '# Report\n\nNo frontmatter\n'
    });
    const textarea = await openSource();
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByText('Frontmatter is required before accepting.')).toBeTruthy();
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    expect(textarea.value).toBe('# Report\n\nNo frontmatter\n');
  });

  it('renders Markdown and OpenUI CodeDiff blocks together in the editor', async () => {
    const text = [
      '# Plan',
      '',
      'Intro **bold** text.',
      '',
      '```openui',
      'root = CodeDiff([{path: "web/src/lib/docs.ts", language: "ts", before: "const status = \'open\';", after: "const status = \'accepted\';"}])',
      '```',
      '',
      'After the block.'
    ].join('\n');
    mocks.doc.mockResolvedValue({ ...detail, text });
    await openDoc();
    expect(await screen.findByRole('heading', { name: 'Plan' })).toBeTruthy();
    expect(await screen.findByText('Proposed changes')).toBeTruthy();
    expect(screen.getByText('web/src/lib/docs.ts')).toBeTruthy();
    expect(screen.getByText('After the block.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Apply/i })).toBeNull();
    const rows = document.querySelectorAll('[data-testid="code-diff"] [data-diff-line]');
    expect([...rows].some((row) => row.classList.contains('diff-add'))).toBe(true);
    expect([...rows].some((row) => row.classList.contains('diff-del'))).toBe(true);
  });

  it('falls back to raw OpenUI source in the editor for unknown components', async () => {
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '# Heading\n\n```openui\nroot = UnknownWidget("nope")\n```'
    });
    await openDoc();
    expect(await screen.findByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect((await screen.findByTestId('openui-raw')).textContent).toContain('root = UnknownWidget("nope")');
  });

  it('ActionBar inserts its prompt into the composer without saving the doc', async () => {
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = ActionBar([{label: "Insert fix", prompt: "Fix the issue please"}])\n```'
    });
    await openDoc();
    await fireEvent.click(await screen.findByRole('button', { name: 'Insert fix' }));
    expect(mocks.insertIntoComposer).toHaveBeenCalledWith('s1', 'Fix the issue please');
    expect(mocks.saveDoc).not.toHaveBeenCalled();
  });
});
const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id,
  kind: 'builtin',
  enabled,
  devMode: false,
  active: enabled,
  state: enabled ? 'running' : 'disabled',
  generation: 0,
  error: null,
  manifest: null
});

function waitingDoc(text: string) {
  return {
    ...detail,
    status: 'waiting-approval',
    resolution: null,
    text
  };
}

const grillText = [
  '---',
  'title: Broken thing',
  'status: waiting-approval',
  '---',
  '',
  '```openui',
  'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", detail: "In the preview", recommended: true}, {label: "Composer"}]}])',
  '```',
  ''
].join('\n');

describe('DocsPanel Grill and Board', () => {
  it('Grill answers append under Answers and save through versioned doc save', async () => {
    mocks.doc.mockResolvedValue(waitingDoc(grillText));
    mocks.saveDoc.mockImplementationOnce(async (_pid: string, body: { text: string }) => ({
      ...waitingDoc(grillText),
      text: body.text,
      version: 'v2'
    }));
    await openDoc();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), { target: { value: 'Keep it small' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1));
    const body = mocks.saveDoc.mock.calls[0][1] as { text: string; baseVersion: string };
    expect(body.baseVersion).toBe('v1');
    expect(body.text).toContain('## Answers');
    expect(body.text).toContain('Grill: Board preview placement (1 question)');
    expect(body.text).toContain('1. Where should it open?:\n  A · Inline board — In the preview');
    expect(body.text).toContain('Broader clarification:\n  Keep it small');
    expect((body.text.match(/^Grill: Board preview placement \(1 question\)$/gm) ?? [])).toHaveLength(1);
    expect((body.text.match(/A · Inline board — In the preview/g) ?? [])).toHaveLength(1);
    const card = await screen.findByTestId('grill');
    expect(within(card).getByText('Answers saved to the issue')).toBeTruthy();
    expect(within(card).getByText('1/1 saved')).toBeTruthy();
    expect(within(card).queryByRole('button', { name: 'Send all answers' })).toBeNull();
    expect(within(card).queryByText('Where should it open?')).toBeNull();
    expect(within(card).queryByRole('button', { name: /Inline board/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Accept' })).toBeTruthy();
  });

  it('keeps appended Grill answers and conflict UI on a 409 save', async () => {
    mocks.doc.mockResolvedValue(waitingDoc(grillText));
    mocks.saveDoc.mockRejectedValueOnce(new Error('409 conflict'));
    await openDoc();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    const card = await screen.findByTestId('grill');
    expect((await within(card).findByRole('alert')).textContent).toBe('409 conflict');
    expect(within(card).getByText('Before you send')).toBeTruthy();
    expect(within(card).getByRole('button', { name: 'Send all answers again' })).toBeTruthy();
    expect(within(card).queryByText('Answers saved to the issue')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
    expect(textarea.value).toContain('## Answers');
    expect(textarea.value).toContain('Grill: Board preview placement (1 question)');
    expect(textarea.value).toContain('1. Where should it open?:\n  A · Inline board');
  });

  it('retries a failed Grill save without duplicating the appended round', async () => {
    mocks.doc.mockResolvedValue(waitingDoc(grillText));
    mocks.saveDoc.mockRejectedValueOnce(new Error('disk full'));
    mocks.saveDoc.mockImplementationOnce(async (_pid: string, body: { text: string }) => ({
      ...waitingDoc(grillText),
      text: body.text,
      version: 'v2'
    }));
    await openDoc();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    const card = await screen.findByTestId('grill');
    expect((await within(card).findByRole('alert')).textContent).toBe('disk full');
    await fireEvent.click(within(card).getByRole('button', { name: 'Send all answers again' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(2));
    const retried = mocks.saveDoc.mock.calls[1][1].text as string;
    expect((retried.match(/^Grill: Board preview placement \(1 question\)$/gm) ?? [])).toHaveLength(1);
    expect((retried.match(/A · Inline board/g) ?? [])).toHaveLength(1);
    expect(await within(await screen.findByTestId('grill')).findByText('Answers saved to the issue')).toBeTruthy();
    expect(within(screen.getByTestId('grill')).queryByRole('button', { name: 'Send all answers again' })).toBeNull();
  });

  it('keeps the Grill wizard and optimistic text on a failed save without conflict UI', async () => {
    mocks.doc.mockResolvedValue(waitingDoc(grillText));
    mocks.saveDoc.mockRejectedValueOnce(new Error('disk full'));
    await openDoc();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    const card = await screen.findByTestId('grill');
    expect((await within(card).findByRole('alert')).textContent).toBe('disk full');
    expect(within(card).getByText('Before you send')).toBeTruthy();
    expect(within(card).getByRole('button', { name: 'Send all answers again' })).toBeTruthy();
    expect(within(card).queryByText('Answers saved to the issue')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
    expect(textarea.value).toContain('## Answers');
    expect(textarea.value).toContain('Grill: Board preview placement (1 question)');
  });

  it('shows only the saved status row after reloading a doc with a count marker', async () => {
    const savedText = [
      '---',
      'title: Broken thing',
      'status: waiting-approval',
      '---',
      '',
      '```openui',
      'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", detail: "In the preview", recommended: true}]}, {question: "How compact?", options: [{label: "One row"}]}])',
      '```',
      '',
      '## Answers',
      '',
      'Grill: Board preview placement (2 questions)',
      '1. Where should it open?:',
      '  A · Inline board — In the preview',
      '2. How compact?:',
      '  A · One row',
      ''
    ].join('\n');
    mocks.doc.mockResolvedValue(waitingDoc(savedText));
    await openDoc();
    const card = await screen.findByTestId('grill');
    expect(within(card).getByText('Answers saved to the issue')).toBeTruthy();
    expect(within(card).getByText('2/2 saved')).toBeTruthy();
    expect(within(card).queryByRole('button', { name: /Inline board/ })).toBeNull();
    expect(within(card).queryByRole('button', { name: 'Send all answers' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
    expect((textarea.value.match(/^Grill: Board preview placement \(2 questions\)$/gm) ?? [])).toHaveLength(1);
    expect((textarea.value.match(/A · Inline board — In the preview/g) ?? [])).toHaveLength(1);
  });

  it('does not treat a legacy count-less doc marker as saved', async () => {
    const legacyText = [
      '---',
      'title: Broken thing',
      'status: waiting-approval',
      '---',
      '',
      '```openui',
      'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", recommended: true}]}, {question: "How compact?", options: [{label: "One row"}]}])',
      '```',
      '',
      '## Answers',
      '',
      'Grill: Board preview placement',
      '1. Where should it open?:',
      '  A · Inline board',
      ''
    ].join('\n');
    mocks.doc.mockResolvedValue(waitingDoc(legacyText));
    await openDoc();
    const card = await screen.findByTestId('grill');
    expect(within(card).getByText('Question 1 of 2')).toBeTruthy();
    expect(within(card).queryByText('Answers saved to the issue')).toBeNull();
    expect(within(card).queryByText('2/2 saved')).toBeNull();
  });

  it('embeds a read-only Board iframe, resolves title/height and opens the Editor on header click', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', true)];
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({ slug: 'session-sidebar', title: 'Page', boards: [{ id: '01-phone-session', title: 'Phone header' }] })
    });
    vi.stubGlobal('fetch', fetchMock);
    const openEditor = vi.fn();
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session", "Phone session header", 520)\n```'
    });
    await openDoc({ openEditor });
    const iframe = await screen.findByTestId('wickslate-board-iframe');
    expect(iframe.getAttribute('src')).toBe('/ext/wickslate/api/projects/p1/embed/session-sidebar/01-phone-session');
    expect(iframe.getAttribute('sandbox')).toBe('allow-scripts');
    expect(iframe.getAttribute('style')).toContain('height: 520px');
    expect(fetchMock).toHaveBeenCalledWith(
      '/ext/wickslate/api/projects/p1/pages/session-sidebar',
      expect.objectContaining({ signal: expect.any(AbortSignal) })
    );
    expect(screen.getByText('Phone session header')).toBeTruthy();
    expect(screen.getByText('Read-only')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Open session-sidebar/01-phone-session in Editor' }));
    expect(openEditor).toHaveBeenCalledWith('session-sidebar', '01-phone-session');
  });

  it('uses the board title and default height when Board title and height are omitted', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', true)];
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        status: 200,
        json: async () => ({ slug: 'session-sidebar', boards: [{ id: '01-phone-session', title: 'Resolved board title' }] })
      })
    );
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openDoc();
    const iframe = await screen.findByTestId('wickslate-board-iframe');
    expect(screen.getByText('Resolved board title')).toBeTruthy();
    expect(iframe.getAttribute('style')).toContain('height: 420px');
  });

  it('shows an inline Board error when the wickslate plugin is disabled', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', false)];
    const fetchMock = vi.fn();
    vi.stubGlobal('fetch', fetchMock);
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openDoc();
    expect((await screen.findByTestId('wickslate-board-error')).textContent).toContain('Wickslate plugin is disabled');
    expect(screen.queryByTestId('wickslate-board-iframe')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('shows an inline Board error for invalid references without fetching', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', true)];
    const fetchMock = vi.fn();
    vi.stubGlobal('fetch', fetchMock);
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("../secret", "01-phone-session")\n```'
    });
    await openDoc();
    expect((await screen.findByTestId('wickslate-board-error')).textContent).toContain('Invalid board reference');
    expect(screen.queryByTestId('wickslate-board-iframe')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('shows an inline Board error when the page or board is missing or unsafe', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', true)];
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        status: 200,
        json: async () => ({ slug: 'session-sidebar', boards: [{ id: 'other', title: 'Other' }] })
      })
    );
    mocks.doc.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openDoc();
    expect((await screen.findByTestId('wickslate-board-error')).textContent).toContain(
      'Board 01-phone-session was not found on page session-sidebar'
    );
    expect(screen.queryByTestId('wickslate-board-iframe')).toBeNull();
  });
});

describe('DocsPanel voice input', () => {
  it('hides the dictation controls while the transcribe plugin is disabled', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('plugin.transcribe', false)];
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    expect(screen.queryByRole('button', { name: 'Dictate doc title' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Dictate doc description' })).toBeNull();
  });

  it('dictates into the new doc title and description editor', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('plugin.transcribe', true)];
    mocks.transcribe.mockResolvedValueOnce({ text: 'Crash on save' }).mockResolvedValueOnce({ text: 'Steps to reproduce.' });
    vi.stubGlobal('navigator', {
      userAgent: '',
      platform: '',
      mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) }
    });
    vi.stubGlobal('MediaRecorder', class {
      static isTypeSupported = () => true;
      mimeType = 'audio/webm';
      state = 'inactive';
      onstop: (() => void) | null = null;
      start() { this.state = 'recording'; }
      stop() { this.state = 'inactive'; this.onstop?.(); }
    });
    const { editor } = await openNew();
    const title = screen.getByRole('textbox', { name: 'Doc title' }) as HTMLInputElement;
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate doc title' }));
    expect((screen.getByRole('button', { name: 'Dictate doc description' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(title.value).toBe('Crash on save'));
    expect(editor.textContent).toBe('');
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate doc description' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(editor.textContent).toContain('Steps to reproduce.'));
    expect(mocks.transcribe).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(editor);
    mocks.createDoc.mockResolvedValueOnce({
      ...detail,
      path: '.wick/docs/issues/002-voice/issue.md',
      spec: null,
      title: 'Crash on save',
      status: 'open',
      text: 'Steps to reproduce.',
      version: 'v1'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createDoc).toHaveBeenCalledWith('p1', {
        template: 'issue',
        title: 'Crash on save',
        body: 'Steps to reproduce.'
      })
    );
  });

  it('cancels dictation when Source toggles and dictates into the Source textarea', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('plugin.transcribe', true)];
    mocks.transcribe.mockResolvedValueOnce({ text: 'Source body' });
    vi.stubGlobal('navigator', {
      userAgent: '',
      platform: '',
      mediaDevices: { getUserMedia: vi.fn().mockResolvedValue({ getTracks: () => [] }) }
    });
    vi.stubGlobal('MediaRecorder', class {
      static isTypeSupported = () => true;
      mimeType = 'audio/webm';
      state = 'inactive';
      onstop: (() => void) | null = null;
      start() { this.state = 'recording'; }
      stop() { this.state = 'inactive'; this.onstop?.(); }
    });
    await openNew();
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate doc description' }));
    await screen.findByRole('button', { name: 'Stop recording' });
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    expect(screen.queryByRole('button', { name: 'Stop recording' })).toBeNull();
    expect(screen.queryByText(/Recording/)).toBeNull();
    const textarea = screen.getByRole('textbox', { name: 'Doc text' }) as HTMLTextAreaElement;
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate doc description' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(textarea.value).toBe('Source body'));
    expect(document.activeElement).toBe(textarea);
    expect(mocks.transcribe).toHaveBeenCalledTimes(1);
  });
});


describe('DocsPanel templates, tracking, move, and ignore fixes', () => {
  it('picks a template and shows non-blocking soft validation diagnostics', async () => {
    const { editor } = await openNew();
    const template = screen.getByRole('combobox', { name: 'Doc template' }) as HTMLSelectElement;
    expect(template.value).toBe('issue');
    expect([...template.options].map((option) => option.value)).toEqual(['decisions', 'design', 'issue', 'adr', 'guide']);
    await fireEvent.change(template, { target: { value: 'decisions' } });
    expect(screen.getByRole('textbox', { name: 'Spec slug' })).toBeTruthy();
    const diagnostics = await screen.findByTestId('doc-template-diagnostics');
    expect(diagnostics.textContent).toContain('Missing required section "## Problem".');
    expect(diagnostics.textContent).toContain('Missing required section "## Facts".');
    expect(diagnostics.textContent).toContain('Missing required section "## Open questions".');
    expect(editor.textContent).toBe('');
    await fireEvent.input(screen.getByRole('textbox', { name: 'Spec slug' }), { target: { value: 'demo' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Decision log' } });
    mocks.createDoc.mockResolvedValueOnce({
      ...detail,
      kind: 'decisions',
      path: '.wick/docs/specs/demo/decisions.md',
      spec: 'demo',
      title: 'Decision log'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createDoc).toHaveBeenCalledWith('p1', {
        template: 'decisions',
        title: 'Decision log',
        spec: 'demo'
      })
    );
  });

  it('warns about disallowed OpenUI components without blocking save', async () => {
    mocks.doc.mockResolvedValue({
      ...detail,
      text: [
        '---',
        'title: Broken thing',
        'status: open',
        '---',
        '',
        '## Problem',
        '',
        'P',
        '',
        '## Acceptance',
        '',
        'A',
        '',
        '## Notes',
        '',
        '```openui',
        'root = BarChart([])',
        '```',
        ''
      ].join('\n')
    });
    await openDoc();
    const diagnostics = screen.getByTestId('doc-template-diagnostics');
    expect(diagnostics.textContent).toContain('Component BarChart is not allowed in issue docs.');
    expect(diagnostics.textContent).not.toContain('Missing required section');
    mocks.saveDoc.mockResolvedValueOnce({ ...detail, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveDoc).toHaveBeenCalledTimes(1));
  });

  it('toggles tracking only on managed docs and retries conflicts with force', async () => {
    mocks.setDocTracking.mockResolvedValueOnce({ ...detail, local: true });
    await openDoc();
    expect(screen.queryByTestId('move-to-spec')).toBeNull();
    const toggle = screen.getByRole('switch', { name: 'Tracked' });
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(screen.getByTestId('tracking-state').textContent).toBe('Tracked');
    await fireEvent.click(toggle);
    await waitFor(() =>
      expect(mocks.setDocTracking).toHaveBeenCalledWith('p1', {
        path: detail.path,
        local: true,
        baseVersion: 'v1'
      })
    );
    await waitFor(() => expect(screen.getByTestId('tracking-state').textContent).toBe('Local only'));
    expect(screen.getByRole('switch', { name: 'Tracked' }).getAttribute('aria-checked')).toBe('false');
    const warning = 'next commit deletes this Doc for everyone; git history retains earlier versions.';
    mocks.setDocTracking.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('switch', { name: 'Tracked' }));
    expect(await screen.findByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    mocks.setDocTracking.mockResolvedValueOnce({ ...detail, local: false, warning });
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() =>
      expect(mocks.setDocTracking).toHaveBeenLastCalledWith('p1', {
        path: detail.path,
        local: false,
        baseVersion: 'v1',
        force: true
      })
    );
    expect((await screen.findByTestId('doc-warning')).textContent).toContain(warning);
  });

  it('shows a read-only Tracked pill and no toggle or template diagnostics for Repo Docs', async () => {
    const repoSummary: DocSummaryDto = {
      ...summary,
      path: 'README.md',
      title: 'README',
      kind: 'repo',
      spec: null,
      trackingManaged: false
    };
    mocks.docs.mockResolvedValue([repoSummary]);
    mocks.doc.mockResolvedValue({ ...detail, ...repoSummary, text: '# Readme\n', version: 'v3' });
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: /README/ }));
    await waitForEditor();
    expect(screen.queryByRole('switch', { name: 'Tracked' })).toBeNull();
    expect(screen.getByTestId('tracked-pill').textContent).toBe('Tracked');
    expect(screen.queryByTestId('doc-template-diagnostics')).toBeNull();
  });

  it('moves a loose issue to a spec', async () => {
    const loose: DocSummaryDto = {
      ...summary,
      path: '.wick/docs/issues/0002-loose/issue.md',
      title: 'Loose issue',
      spec: null
    };
    const looseDetail: DocDto = { ...detail, ...loose };
    mocks.docs.mockResolvedValue([loose]);
    mocks.doc.mockResolvedValue(looseDetail);
    const moved: DocDto = {
      ...detail,
      path: '.wick/docs/specs/demo/issues/02-loose/issue.md',
      spec: 'demo',
      version: 'v2'
    };
    mocks.moveDoc.mockResolvedValueOnce(moved);
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: /Loose issue/ }));
    await waitForEditor();
    expect(screen.getByTestId('move-to-spec')).toBeTruthy();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Target spec' }), { target: { value: 'demo' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Move to spec' }));
    await waitFor(() =>
      expect(mocks.moveDoc).toHaveBeenCalledWith('p1', {
        path: loose.path,
        spec: 'demo',
        baseVersion: 'v1'
      })
    );
    expect(await screen.findByText(moved.path)).toBeTruthy();
    expect(screen.queryByTestId('move-to-spec')).toBeNull();
  });

  it('creates a Local only doc when the Local only switch is on', async () => {
    await openNew();
    const localSwitch = screen.getByRole('switch', { name: 'Local only' });
    expect(localSwitch.getAttribute('aria-checked')).toBe('false');
    await fireEvent.click(localSwitch);
    expect(localSwitch.getAttribute('aria-checked')).toBe('true');
    await fireEvent.input(screen.getByRole('textbox', { name: 'Doc title' }), { target: { value: 'Scratch note' } });
    mocks.createDoc.mockResolvedValueOnce({ ...detail, local: true, title: 'Scratch note' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createDoc).toHaveBeenCalledWith('p1', {
        template: 'issue',
        title: 'Scratch note',
        local: true
      })
    );
  });

  it('previews an ignore fix with blast radius and only applies after confirmation', async () => {
    const hit = { source: '.gitignore', line: 2, pattern: '*.log', path: summary.path };
    const ignoredSummary: DocSummaryDto = { ...summary, ignored: true, ignoreHit: hit };
    mocks.docs.mockResolvedValue([ignoredSummary]);
    mocks.doc.mockResolvedValue({ ...detail, ignoreHits: [hit] });
    mocks.ignoreFixPreview.mockResolvedValue({
      source: '.gitignore',
      sourceText: 'node_modules\n*.log\n!keep.log\n',
      line: 2,
      pattern: '*.log',
      affectedPaths: ['.wick/docs/a.md', '.wick/docs/b.md'],
      sourceVersion: 'abc123'
    });
    mocks.applyIgnoreFix.mockResolvedValue({
      source: '.gitignore',
      line: 2,
      affectedPaths: ['.wick/docs/a.md', '.wick/docs/b.md'],
      remainingHits: []
    });
    setup();
    const row = await screen.findByRole('button', { name: /Broken thing/ });
    expect(within(row).getByTestId('doc-ignored')).toBeTruthy();
    await fireEvent.click(row);
    await waitForEditor();
    await waitFor(() =>
      expect(screen.getByTestId('ignore-fix-banner').textContent).toContain('Blast radius: 2 tracked files')
    );
    const banner = screen.getByTestId('ignore-fix-banner');
    expect(banner.textContent).toContain('Ignored by git: .gitignore:2');
    expect(banner.textContent).toContain('*.log');
    expect(banner.textContent).toContain('.wick/docs/a.md, .wick/docs/b.md');
    expect(banner.textContent).toContain('Nothing changes until you confirm.');
    expect(banner.textContent).toContain('- *.log');
    expect(banner.textContent).toContain('+ # wick ignore-fix: *.log');
    expect(mocks.applyIgnoreFix).not.toHaveBeenCalled();
    await fireEvent.click(within(banner).getByRole('button', { name: 'Apply fix' }));
    expect(within(banner).getByRole('button', { name: 'Confirm apply' })).toBeTruthy();
    expect(mocks.applyIgnoreFix).not.toHaveBeenCalled();
    await fireEvent.click(within(banner).getByRole('button', { name: 'Cancel' }));
    expect(within(banner).queryByRole('button', { name: 'Confirm apply' })).toBeNull();
    expect(mocks.applyIgnoreFix).not.toHaveBeenCalled();
    await fireEvent.click(within(banner).getByRole('button', { name: 'Apply fix' }));
    await fireEvent.click(within(banner).getByRole('button', { name: 'Confirm apply' }));
    await waitFor(() =>
      expect(mocks.applyIgnoreFix).toHaveBeenCalledWith('p1', {
        path: detail.path,
        source: '.gitignore',
        line: 2,
        baseVersion: 'abc123',
        edit: 'node_modules\n# wick ignore-fix: *.log\n!keep.log\n'
      })
    );
    await waitFor(() => expect(screen.queryByTestId('ignore-fix-banner')).toBeNull());
    expect(mocks.ignoreFixPreview).toHaveBeenCalledWith('p1', detail.path);
  });
  it('keeps the tracking warning through a refresh poll', async () => {
    const warning = 'next commit deletes this Doc for everyone; git history retains earlier versions.';
    mocks.setDocTracking.mockResolvedValueOnce({ ...detail, local: true, warning });
    await openDoc();
    await fireEvent.click(screen.getByRole('switch', { name: 'Tracked' }));
    expect((await screen.findByTestId('doc-warning')).textContent).toContain(warning);
    const calls = mocks.doc.mock.calls.length;
    mocks.doc.mockResolvedValue({ ...detail, local: true });
    mocks.docs.mockResolvedValue([{ ...summary, local: true }]);
    await fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    await waitFor(() => expect(mocks.doc.mock.calls.length).toBeGreaterThan(calls));
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(screen.getByTestId('doc-warning').textContent).toContain(warning);
  });

  it('keeps ignore-fix confirmation through a refresh poll', async () => {
    const hit = { source: '.gitignore', line: 2, pattern: '*.log', path: summary.path };
    mocks.docs.mockResolvedValue([{ ...summary, ignored: true, ignoreHit: hit }]);
    mocks.doc.mockResolvedValue({ ...detail, ignoreHits: [hit] });
    mocks.ignoreFixPreview.mockResolvedValue({
      source: '.gitignore',
      sourceText: 'node_modules\n*.log\n!keep.log\n',
      line: 2,
      pattern: '*.log',
      affectedPaths: ['.wick/docs/a.md'],
      sourceVersion: 'abc123'
    });
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: /Broken thing/ }));
    await waitForEditor();
    await waitFor(() =>
      expect(screen.getByTestId('ignore-fix-banner').textContent).toContain('Blast radius: 1 tracked file')
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Apply fix' }));
    expect(screen.getByRole('button', { name: 'Confirm apply' })).toBeTruthy();
    const docCalls = mocks.doc.mock.calls.length;
    await fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    await waitFor(() => expect(mocks.doc.mock.calls.length).toBeGreaterThan(docCalls));
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(screen.getByRole('button', { name: 'Confirm apply' })).toBeTruthy();
    expect(mocks.ignoreFixPreview).toHaveBeenCalledTimes(1);
  });

  it('reloads the ignore-fix preview on 409 instead of force-saving the doc', async () => {
    const hit = { source: '.gitignore', line: 2, pattern: '*.log', path: summary.path };
    const preview = {
      source: '.gitignore',
      sourceText: 'node_modules\n*.log\n!keep.log\n',
      line: 2,
      pattern: '*.log',
      affectedPaths: ['.wick/docs/a.md'],
      sourceVersion: 'abc123'
    };
    mocks.docs.mockResolvedValue([{ ...summary, ignored: true, ignoreHit: hit }]);
    mocks.doc.mockResolvedValue({ ...detail, ignoreHits: [hit] });
    mocks.ignoreFixPreview.mockResolvedValueOnce(preview).mockResolvedValueOnce({ ...preview, sourceVersion: 'def456' });
    mocks.applyIgnoreFix
      .mockRejectedValueOnce(new Error('409 conflict'))
      .mockResolvedValueOnce({
        source: '.gitignore',
        line: 2,
        affectedPaths: ['.wick/docs/a.md'],
        remainingHits: []
      });
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: /Broken thing/ }));
    await waitForEditor();
    await waitFor(() =>
      expect(screen.getByTestId('ignore-fix-banner').textContent).toContain('Blast radius: 1 tracked file')
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Apply fix' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Confirm apply' }));
    expect(await screen.findByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() => expect(mocks.ignoreFixPreview).toHaveBeenCalledTimes(2));
    expect(mocks.saveDoc).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Overwrite with mine' })).toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'Apply fix' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Confirm apply' }));
    await waitFor(() =>
      expect(mocks.applyIgnoreFix).toHaveBeenLastCalledWith('p1', {
        path: detail.path,
        source: '.gitignore',
        line: 2,
        baseVersion: 'def456',
        edit: 'node_modules\n# wick ignore-fix: *.log\n!keep.log\n'
      })
    );
    expect(mocks.saveDoc).not.toHaveBeenCalled();
  });
});

describe('DocsPanel loading and error states', () => {
  it('shows a matched docs skeleton until the list resolves', async () => {
    let resolveDocs!: (docs: DocSummaryDto[]) => void;
    mocks.docs.mockReturnValue(new Promise<DocSummaryDto[]>((resolve) => { resolveDocs = resolve; }));
    setup();
    expect(screen.getByRole('status', { name: 'Loading docs' })).toBeTruthy();
    expect(screen.queryByText('No docs yet')).toBeNull();
    resolveDocs([]);
    expect(await screen.findByText('No docs yet')).toBeTruthy();
    expect(screen.queryByRole('status', { name: 'Loading docs' })).toBeNull();
  });

  it('shows a matched editor skeleton while a doc opens', async () => {
    let resolveDoc!: (doc: DocDto) => void;
    mocks.doc.mockReturnValue(new Promise<DocDto>((resolve) => { resolveDoc = resolve; }));
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: /Broken thing/ }));
    expect(screen.getByRole('status', { name: 'Loading editor' })).toBeTruthy();
    resolveDoc(detail);
    await waitForEditor();
    expect(screen.queryByRole('status', { name: 'Loading editor' })).toBeNull();
  });

  it('shows the load error instead of a false empty docs state', async () => {
    mocks.docs.mockRejectedValue(new Error('docs unavailable'));
    setup();
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.queryByText('No docs yet')).toBeNull();
    expect(screen.queryByRole('status', { name: 'Loading docs' })).toBeNull();
  });
});
