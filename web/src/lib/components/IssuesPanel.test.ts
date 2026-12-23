import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import IssuesPanel from './IssuesPanel.svelte';
import { fixText } from '$lib/issues';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';

const mocks = vi.hoisted(() => ({
  issues: vi.fn(),
  issue: vi.fn(),
  createIssue: vi.fn(),
  saveIssue: vi.fn(),
  attachIssueImage: vi.fn(),
  insertIntoComposer: vi.fn(),
  transcribe: vi.fn()
}));

vi.mock('$lib/api', () => ({
  api: {
    issues: mocks.issues,
    issue: mocks.issue,
    createIssue: mocks.createIssue,
    saveIssue: mocks.saveIssue,
    attachIssueImage: mocks.attachIssueImage,
    transcribe: mocks.transcribe
  },
  sessionFileBase: (id: string) => `/api/sessions/${id}/file`
}));
vi.mock('$lib/composerInsert.svelte', () => ({ insertIntoComposer: mocks.insertIntoComposer }));

const summary = { id: '001-first', title: 'Broken thing', status: 'open' };
const detail = {
  ...summary,
  text: '# Broken thing\n\nDetails here.',
  version: 'v1',
  path: '.wick/issues/001-first/issue.md'
};

function setup(extra: Record<string, unknown> = {}) {
  return render(IssuesPanel, { sessionId: 's1', projectId: 'p1', ...extra });
}

async function waitForEditor(container: ParentNode = document) {
  await waitFor(() => expect(container.querySelector('.ProseMirror')).toBeTruthy(), { timeout: 5000 });
  return container.querySelector('.ProseMirror') as HTMLElement;
}

async function openIssue(extra: Record<string, unknown> = {}) {
  setup(extra);
  const row = await screen.findByRole('button', { name: /Broken thing/ });
  await fireEvent.click(row);
  return waitForEditor();
}

async function openSource(extra: Record<string, unknown> = {}) {
  await openIssue(extra);
  await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
  return screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
}

async function openNew(extra: Record<string, unknown> = {}) {
  const view = setup(extra);
  await fireEvent.click(await screen.findByRole('button', { name: 'New' }));
  return waitForEditor(view.container);
}

function png(name: string, type = 'image/png'): File {
  return new File(['pixels'], name, { type });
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

beforeEach(() => {
  for (const fn of Object.values(mocks)) fn.mockReset();
  mocks.issues.mockResolvedValue([summary]);
  mocks.issue.mockResolvedValue(detail);
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('IssuesPanel', () => {
  it('renders the issue list with one status badge per row', async () => {
    mocks.issues.mockResolvedValue([
      summary,
      { id: '002-two', title: 'Waiting issue', status: 'waiting-approval' },
      { id: '003-three', title: 'Accepted issue', status: 'accepted' },
      { id: '004-four', title: 'Fixed issue', status: 'fixed' }
    ]);
    setup();
    expect(await screen.findByText('Broken thing')).toBeTruthy();
    expect(screen.getByText('001')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'New' })).toBeTruthy();
    const rows = [
      ['Broken thing', 'open'],
      ['Waiting issue', 'waiting-approval'],
      ['Accepted issue', 'accepted'],
      ['Fixed issue', 'fixed']
    ] as const;
    for (const [title, status] of rows) {
      const row = screen.getByRole('button', { name: new RegExp(title) });
      expect(within(row).getAllByTestId('issue-status-badge').map((badge) => badge.textContent?.trim())).toEqual([status]);
    }
  });

  it('renders markdown in the editor and edits the whole text through Source', async () => {
    mocks.issue.mockResolvedValue({ ...detail, text: '# Heading\n\nSome **bold** text.' });
    await openIssue();
    expect(screen.getByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Preview' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    expect(textarea.value).toBe('# Heading\n\nSome **bold** text.');
    await fireEvent.input(textarea, {
      target: { value: '---\ntitle: Broken thing\n---\n\n# Edited' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    expect(await screen.findByRole('heading', { name: 'Edited' })).toBeTruthy();
  });

  it('keeps unsaved edits through a poll that changed the file', async () => {
    const editor = await openIssue();
    dispatchPaste(editor, [], 'my unsaved edit');
    await waitFor(() => expect(editor.textContent).toContain('my unsaved edit'));
    mocks.issue.mockResolvedValue({ ...detail, text: 'changed on disk', version: 'v2' });
    document.dispatchEvent(new Event('visibilitychange'));
    expect(await screen.findByText('Changed on disk')).toBeTruthy();
    expect(editor.textContent).toContain('my unsaved edit');
    expect(mocks.issue.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it('shows both conflict actions on 409 and Overwrite sends force', async () => {
    const textarea = await openSource();
    await fireEvent.input(textarea, { target: { value: 'my version' } });
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(textarea.value).toBe('my version');
    mocks.saveIssue.mockResolvedValueOnce({ ...detail, text: 'my version', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    expect(mocks.saveIssue.mock.calls[1][0]).toBe('p1');
    expect(mocks.saveIssue.mock.calls[1][1]).toBe('001-first');
    expect(mocks.saveIssue.mock.calls[1][2]).toMatchObject({ text: 'my version', force: true });
  });

  it('Fix inserts the fix prompt into the composer for its Session', async () => {
    await openIssue();
    await fireEvent.click(screen.getByRole('button', { name: 'Fix' }));
    expect(mocks.insertIntoComposer).toHaveBeenCalledWith('s1', fixText('.wick/issues/001-first/issue.md'));
  });

  it('creates a new issue on first Save', async () => {
    const editor = await openNew();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue title' }), { target: { value: 'Fresh issue' } });
    dispatchPaste(editor, [], 'Body text');
    await waitFor(() => expect(editor.textContent).toContain('Body text'));
    mocks.createIssue.mockResolvedValueOnce({
      id: '002-fresh-issue',
      title: 'Fresh issue',
      status: 'open',
      text: 'Body text',
      version: 'v1',
      path: '.wick/issues/002-fresh-issue/issue.md'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.createIssue).toHaveBeenCalledWith('p1', { title: 'Fresh issue', body: 'Body text' }));
    expect(mocks.saveIssue).not.toHaveBeenCalled();
    expect(screen.queryByRole('textbox', { name: 'Issue title' })).toBeNull();
  });

  it('keeps Save and Fix disabled while saving and does not create duplicates', async () => {
    let resolveCreated!: (value: typeof detail) => void;
    const pending = new Promise<typeof detail>((resolve) => {
      resolveCreated = resolve;
    });
    mocks.createIssue.mockReturnValueOnce(pending);
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue title' }), { target: { value: 'Once' } });
    const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    await Promise.all([fireEvent.click(save), fireEvent.click(save)]);
    expect(mocks.createIssue).toHaveBeenCalledTimes(1);
    expect(save.disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Fix' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('button', { name: 'Attach image' })).toBeNull();
    resolveCreated({ ...detail, id: '002-once', title: 'Once', text: '', path: '.wick/issues/002-once/issue.md' });
    await waitFor(() => expect(save.disabled).toBe(false));
  });

  it('Reload discards local edits and loads the disk version', async () => {
    const textarea = await openSource();
    await fireEvent.input(textarea, { target: { value: 'my version' } });
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await screen.findByRole('button', { name: 'Reload (discard mine)' });
    mocks.issue.mockResolvedValueOnce({ ...detail, text: 'disk version', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Reload (discard mine)' }));
    await waitFor(() => expect(textarea.value).toBe('disk version'));
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('resolves attachment images in the editor', async () => {
    mocks.issue.mockResolvedValue({ ...detail, text: '![shot](attachments/shot.png)' });
    await openIssue();
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/issues/001-first/attachments/shot.png');
    expect(img.dataset.imagePath).toBe('attachments/shot.png');
  });

  it('leaves attachment links untouched in a new issue until it is saved', async () => {
    await openNew();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue text' }), {
      target: { value: '![shot](attachments/shot.png)' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toBe('attachments/shot.png');
  });

  it('creates on first pasted image and saves the inserted image line', async () => {
    const editor = await openNew();
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue title' }), { target: { value: 'New with shot' } });
    dispatchPaste(editor, [], 'Body');
    await waitFor(() => expect(editor.textContent).toContain('Body'));
    const created = {
      id: '002-shot',
      title: 'New with shot',
      status: 'open',
      text: 'Body',
      version: 'v1',
      path: '.wick/issues/002-shot/issue.md'
    };
    mocks.createIssue.mockResolvedValueOnce(created);
    mocks.attachIssueImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveIssue.mockImplementationOnce(async (_projectId: string, _issue: string, body: { text: string }) => ({
      ...created,
      text: body.text,
      version: 'v2'
    }));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    expect(mocks.createIssue).toHaveBeenCalledWith('p1', { title: 'New with shot', body: 'Body' });
    expect(mocks.attachIssueImage).toHaveBeenCalledWith(
      'p1',
      '002-shot',
      expect.objectContaining({ name: 'shot.jpg', imageBase64: expect.any(String) })
    );
    expect(mocks.saveIssue).toHaveBeenCalledWith(
      'p1',
      '002-shot',
      expect.objectContaining({
        text: expect.stringContaining('![shot](attachments/shot.png)'),
        baseVersion: 'v1'
      })
    );
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/issues/002-shot/attachments/shot.png');
  });

  it('shows upload save failures and retries without uploading twice', async () => {
    const editor = await openIssue();
    mocks.attachIssueImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveIssue.mockRejectedValueOnce(new Error('500 save failed'));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    expect(await screen.findByText('500 save failed')).toBeTruthy();
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    const img = await screen.findByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/issues/001-first/attachments/shot.png');
    const failed = mocks.saveIssue.mock.calls[0][2] as { text: string };
    expect(failed.text).toContain('![shot](attachments/shot.png)');
    mocks.saveIssue.mockResolvedValueOnce({ ...detail, text: failed.text, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('500 save failed')).toBeNull();
  });

  it('shows the conflict bar when an upload save hits a 409 without uploading twice', async () => {
    const editor = await openIssue();
    mocks.attachIssueImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    const failed = mocks.saveIssue.mock.calls[0][2] as { text: string };
    expect(failed.text).toContain('![shot](attachments/shot.png)');
    mocks.saveIssue.mockResolvedValueOnce({ ...detail, text: failed.text, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Overwrite with mine' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    expect(mocks.saveIssue.mock.calls[1][2]).toMatchObject({ text: failed.text, force: true });
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('waits for an in-flight manual save before saving the pasted image line', async () => {
    const editor = await openIssue();
    let releaseManual!: (value: typeof detail) => void;
    const manual = new Promise<typeof detail>((resolve) => {
      releaseManual = resolve;
    });
    mocks.saveIssue.mockReturnValueOnce(manual);
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    mocks.attachIssueImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    dispatchPaste(editor, [png('shot.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(editor.querySelector('img[data-image-path]')).toBeTruthy());
    mocks.saveIssue.mockImplementationOnce(async (_pid: string, _id: string, body: { text: string }) => ({
      ...detail,
      text: body.text,
      version: 'v3'
    }));
    releaseManual({ ...detail, version: 'v2' });
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    const second = mocks.saveIssue.mock.calls[1][2] as { text: string; baseVersion: string };
    expect(second.text).toContain('![shot](attachments/shot.png)');
    expect(second.baseVersion).toBe('v2');
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    expect(editor.querySelector('img[data-image-path]')).toBeTruthy();
  });

  it('does not leave a pending upload save when the editor closes before upload finishes', async () => {
    const editor = await openIssue();
    let releaseAttach!: (value: { path: string }) => void;
    mocks.attachIssueImage.mockReturnValueOnce(
      new Promise<{ path: string }>((resolve) => {
        releaseAttach = resolve;
      })
    );
    mocks.saveIssue.mockResolvedValue({ ...detail, version: 'v2' });
    dispatchPaste(editor, [png('late.jpg', 'image/jpeg')]);
    await waitFor(() => expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1));
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    releaseAttach({ path: 'attachments/late.png' });
    await new Promise((resolve) => setTimeout(resolve, 20));
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const editor2 = await waitForEditor();
    dispatchPaste(editor2, [], 'fresh edit');
    await waitFor(() => expect(editor2.textContent).toContain('fresh edit'));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(mocks.saveIssue).not.toHaveBeenCalled();
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
  });

  it('requires a title before uploading an image on a new issue', async () => {
    const editor = await openNew();
    dispatchPaste(editor, [png('shot.png')]);
    expect(await screen.findByText('Add a title first')).toBeTruthy();
    expect(mocks.createIssue).not.toHaveBeenCalled();
    expect(mocks.attachIssueImage).not.toHaveBeenCalled();
  });

  it('hands Back to the panel host and asks before discarding unsaved edits', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    let back: (() => boolean) | null = null;
    const editor = await openIssue({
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
    expect(screen.getByTestId('issue-editor')).toBeTruthy();
    expect(editor.textContent).toContain('unsaved draft');
    confirm.mockReturnValue(true);
    expect(back!()).toBe(true);
    await waitFor(() => expect(screen.getByRole('button', { name: 'New' })).toBeTruthy());
    expect(back!()).toBe(false);
    confirm.mockRestore();
  });

  it('shows the status badge in detail and no Accept for open issues', async () => {
    await openIssue();
    expect(screen.getByTestId('issue-status-badge').textContent?.trim()).toBe('open');
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
  });

  it('does not show a status badge on the new issue form', async () => {
    setup();
    await fireEvent.click(await screen.findByRole('button', { name: 'New' }));
    expect(screen.getByRole('textbox', { name: 'Issue title' })).toBeTruthy();
    expect(screen.queryByTestId('issue-status-badge')).toBeNull();
  });

  it('Accept rewrites waiting-approval to accepted with versioned save and disappears', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.issue.mockResolvedValue(waiting);
    mocks.saveIssue.mockImplementationOnce(async (_pid: string, _id: string, body: { text: string }) => ({
      ...waiting,
      status: 'accepted',
      text: body.text,
      version: 'v2'
    }));
    const textarea = await openSource();
    expect(screen.getByTestId('issue-status-badge').textContent?.trim()).toBe('waiting-approval');
    expect(textarea.value).toContain('status: waiting-approval');
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    expect(mocks.saveIssue).toHaveBeenCalledWith('p1', '001-first', {
      text: '---\ntitle: Broken thing\nstatus: accepted\n---\n\n## Report\n\nBody\n',
      baseVersion: 'v1'
    });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull());
    expect(screen.getByTestId('issue-status-badge').textContent?.trim()).toBe('accepted');
    expect((screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement).value).toContain('status: accepted');
  });

  it('keeps the standard conflict recovery UI when Accept hits a 409', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.issue.mockResolvedValue(waiting);
    const textarea = await openSource();
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(textarea.value).toContain('status: accepted');
    expect(textarea.value).toContain('Body');
  });

  it('renders Markdown and issue OpenUI CodeDiff blocks together in the editor', async () => {
    const text = [
      '# Plan',
      '',
      'Intro **bold** text.',
      '',
      '```openui',
      'root = CodeDiff([{path: "web/src/lib/issues.ts", language: "ts", before: "const status = \'open\';", after: "const status = \'accepted\';"}])',
      '```',
      '',
      'After the block.'
    ].join('\n');
    mocks.issue.mockResolvedValue({ ...detail, text });
    await openIssue();
    expect(await screen.findByRole('heading', { name: 'Plan' })).toBeTruthy();
    expect(await screen.findByText('Proposed changes')).toBeTruthy();
    expect(screen.getByText('web/src/lib/issues.ts')).toBeTruthy();
    expect(screen.getByText('After the block.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Apply/i })).toBeNull();
    const rows = document.querySelectorAll('[data-testid="code-diff"] [data-diff-line]');
    expect([...rows].some((row) => row.classList.contains('diff-add'))).toBe(true);
    expect([...rows].some((row) => row.classList.contains('diff-del'))).toBe(true);
  });

  it('falls back to raw OpenUI source in the editor for unknown components', async () => {
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '# Heading\n\n```openui\nroot = UnknownWidget("nope")\n```'
    });
    await openIssue();
    expect(await screen.findByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect((await screen.findByTestId('openui-raw')).textContent).toContain('root = UnknownWidget("nope")');
  });

  it('ActionBar inserts its prompt into the composer without saving the issue', async () => {
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = ActionBar([{label: "Insert fix", prompt: "Fix the issue please"}])\n```'
    });
    await openIssue();
    await fireEvent.click(await screen.findByRole('button', { name: 'Insert fix' }));
    expect(mocks.insertIntoComposer).toHaveBeenCalledWith('s1', 'Fix the issue please');
    expect(mocks.saveIssue).not.toHaveBeenCalled();
  });

  it('Grill answers append under Answers and save through versioned issue save', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: [
        '---',
        'title: Broken thing',
        'status: waiting-approval',
        '---',
        '',
        '```openui',
        'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", detail: "In the preview", recommended: true}, {label: "Composer"}]}])',
        '```',
        ''
      ].join('\n')
    };
    mocks.issue.mockResolvedValue(waiting);
    mocks.saveIssue.mockImplementationOnce(async (_pid: string, _id: string, body: { text: string }) => ({
      ...waiting,
      text: body.text,
      version: 'v2'
    }));
    await openIssue();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), { target: { value: 'Keep it small' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    const body = mocks.saveIssue.mock.calls[0][2] as { text: string; baseVersion: string };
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
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: [
        '---',
        'title: Broken thing',
        'status: waiting-approval',
        '---',
        '',
        '```openui',
        'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", recommended: true}]}])',
        '```',
        ''
      ].join('\n')
    };
    mocks.issue.mockResolvedValue(waiting);
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await openIssue();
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
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    expect(textarea.value).toContain('## Answers');
    expect(textarea.value).toContain('Grill: Board preview placement (1 question)');
    expect(textarea.value).toContain('1. Where should it open?:\n  A · Inline board');
  });

  it('retries a failed Grill save without duplicating the appended round', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: [
        '---',
        'title: Broken thing',
        'status: waiting-approval',
        '---',
        '',
        '```openui',
        'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", recommended: true}]}])',
        '```',
        ''
      ].join('\n')
    };
    mocks.issue.mockResolvedValue(waiting);
    mocks.saveIssue.mockRejectedValueOnce(new Error('disk full'));
    mocks.saveIssue.mockImplementationOnce(async (_projectId: string, _issueId: string, body: { text: string }) => ({
      ...waiting,
      text: body.text,
      version: 'v2'
    }));
    await openIssue();
    await fireEvent.click(await screen.findByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    const card = await screen.findByTestId('grill');
    expect((await within(card).findByRole('alert')).textContent).toBe('disk full');
    await fireEvent.click(within(card).getByRole('button', { name: 'Send all answers again' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    const retried = mocks.saveIssue.mock.calls[1][2].text as string;
    expect((retried.match(/^Grill: Board preview placement \(1 question\)$/gm) ?? [])).toHaveLength(1);
    expect((retried.match(/A · Inline board/g) ?? [])).toHaveLength(1);
    expect(await within(await screen.findByTestId('grill')).findByText('Answers saved to the issue')).toBeTruthy();
    expect(within(screen.getByTestId('grill')).queryByRole('button', { name: 'Send all answers again' })).toBeNull();
  });

  it('keeps the Grill wizard and optimistic text on a failed save without conflict UI', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: [
        '---',
        'title: Broken thing',
        'status: waiting-approval',
        '---',
        '',
        '```openui',
        'root = Grill("Board preview placement", [{question: "Where should it open?", options: [{label: "Inline board", recommended: true}]}])',
        '```',
        ''
      ].join('\n')
    };
    mocks.issue.mockResolvedValue(waiting);
    mocks.saveIssue.mockRejectedValueOnce(new Error('disk full'));
    await openIssue();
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
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    expect(textarea.value).toContain('## Answers');
    expect(textarea.value).toContain('Grill: Board preview placement (1 question)');
  });

  it('shows only the saved status row after reloading an Issue with a count marker', async () => {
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
    mocks.issue.mockResolvedValue({ ...detail, status: 'waiting-approval', text: savedText });
    await openIssue();
    const card = await screen.findByTestId('grill');
    expect(within(card).getByText('Answers saved to the issue')).toBeTruthy();
    expect(within(card).getByText('2/2 saved')).toBeTruthy();
    expect(within(card).queryByRole('button', { name: /Inline board/ })).toBeNull();
    expect(within(card).queryByRole('button', { name: 'Send all answers' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    expect((textarea.value.match(/^Grill: Board preview placement \(2 questions\)$/gm) ?? [])).toHaveLength(1);
    expect((textarea.value.match(/A · Inline board — In the preview/g) ?? [])).toHaveLength(1);
  });

  it('does not treat a legacy count-less Issue marker as saved', async () => {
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
    mocks.issue.mockResolvedValue({ ...detail, status: 'waiting-approval', text: legacyText });
    await openIssue();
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
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session", "Phone session header", 520)\n```'
    });
    await openIssue({ openEditor });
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
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openIssue();
    const iframe = await screen.findByTestId('wickslate-board-iframe');
    expect(screen.getByText('Resolved board title')).toBeTruthy();
    expect(iframe.getAttribute('style')).toContain('height: 420px');
  });

  it('shows an inline Board error when the wickslate plugin is disabled', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', false)];
    const fetchMock = vi.fn();
    vi.stubGlobal('fetch', fetchMock);
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openIssue();
    expect((await screen.findByTestId('wickslate-board-error')).textContent).toContain('Wickslate plugin is disabled');
    expect(screen.queryByTestId('wickslate-board-iframe')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('shows an inline Board error for invalid references without fetching', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('wickslate', true)];
    const fetchMock = vi.fn();
    vi.stubGlobal('fetch', fetchMock);
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("../secret", "01-phone-session")\n```'
    });
    await openIssue();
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
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = Board("session-sidebar", "01-phone-session")\n```'
    });
    await openIssue();
    expect((await screen.findByTestId('wickslate-board-error')).textContent).toContain(
      'Board 01-phone-session was not found on page session-sidebar'
    );
    expect(screen.queryByTestId('wickslate-board-iframe')).toBeNull();
  });
});

const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

describe('IssuesPanel voice input', () => {
  it('hides the dictation controls while the transcribe plugin is disabled', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('plugin.transcribe', false)];
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    expect(screen.queryByRole('button', { name: 'Dictate issue title' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Dictate issue description' })).toBeNull();
  });

  it('dictates into the new issue title and description editor', async () => {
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
    const editor = await openNew();
    const title = screen.getByRole('textbox', { name: 'Issue title' }) as HTMLInputElement;
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue title' }));
    expect((screen.getByRole('button', { name: 'Dictate issue description' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(title.value).toBe('Crash on save'));
    expect(editor.textContent).toBe('');
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue description' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(editor.textContent).toContain('Steps to reproduce.'));
    expect(mocks.transcribe).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(editor);
    mocks.createIssue.mockResolvedValueOnce({
      id: '002-voice',
      title: 'Crash on save',
      status: 'open',
      text: 'Steps to reproduce.',
      version: 'v1',
      path: '.wick/issues/002-voice/issue.md'
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(mocks.createIssue).toHaveBeenCalledWith('p1', { title: 'Crash on save', body: 'Steps to reproduce.' })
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
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue description' }));
    await screen.findByRole('button', { name: 'Stop recording' });
    await fireEvent.click(screen.getByRole('button', { name: 'Source' }));
    expect(screen.queryByRole('button', { name: 'Stop recording' })).toBeNull();
    expect(screen.queryByText(/Recording/)).toBeNull();
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue description' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(textarea.value).toBe('Source body'));
    expect(document.activeElement).toBe(textarea);
    expect(mocks.transcribe).toHaveBeenCalledTimes(1);
  });
});
