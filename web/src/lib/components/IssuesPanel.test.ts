import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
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

async function openIssue(extra: Record<string, unknown> = {}) {
  setup(extra);
  const row = await screen.findByRole('button', { name: /Broken thing/ });
  await fireEvent.click(row);
  return screen.findByRole('textbox', { name: 'Issue text' }) as Promise<HTMLTextAreaElement>;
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
  it('renders the issue list with number, title and New without status pills', async () => {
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
    expect(screen.queryByText('open')).toBeNull();
    expect(screen.queryByText('waiting-approval')).toBeNull();
    expect(screen.queryByText('accepted')).toBeNull();
    expect(screen.queryByText('fixed')).toBeNull();
  });

  it('toggles Edit and Preview and renders markdown', async () => {
    mocks.issue.mockResolvedValue({ ...detail, text: '# Heading\n\nSome **bold** text.' });
    const textarea = await openIssue();
    expect(textarea.value).toContain('# Heading');
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(screen.getByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect(screen.queryByRole('textbox', { name: 'Issue text' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
    expect(screen.getByRole('textbox', { name: 'Issue text' })).toBeTruthy();
  });

  it('keeps unsaved edits through a poll that changed the file', async () => {
    const textarea = await openIssue();
    await fireEvent.input(textarea, { target: { value: 'my unsaved edit' } });
    mocks.issue.mockResolvedValue({ ...detail, text: 'changed on disk', version: 'v2' });
    document.dispatchEvent(new Event('visibilitychange'));
    expect(await screen.findByText('Changed on disk')).toBeTruthy();
    expect(textarea.value).toBe('my unsaved edit');
    expect(mocks.issue.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it('shows both conflict actions on 409 and Overwrite sends force', async () => {
    const textarea = await openIssue();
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
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue title' }), { target: { value: 'Fresh issue' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue text' }), { target: { value: 'Body text' } });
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

  it('keeps Save, Fix and Attach disabled while saving and does not create duplicates', async () => {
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
    expect((screen.getByRole('button', { name: 'Attach image' }) as HTMLButtonElement).disabled).toBe(true);
    resolveCreated({ ...detail, id: '002-once', title: 'Once', text: '', path: '.wick/issues/002-once/issue.md' });
    await waitFor(() => expect(save.disabled).toBe(false));
  });

  it('Reload discards local edits and loads the disk version', async () => {
    const textarea = await openIssue();
    await fireEvent.input(textarea, { target: { value: 'my version' } });
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await screen.findByRole('button', { name: 'Reload (discard mine)' });
    mocks.issue.mockResolvedValueOnce({ ...detail, text: 'disk version', version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Reload (discard mine)' }));
    await waitFor(() => expect(textarea.value).toBe('disk version'));
    expect(screen.queryByRole('button', { name: 'Reload (discard mine)' })).toBeNull();
  });

  it('rewrites attachment images in an existing issue preview', async () => {
    mocks.issue.mockResolvedValue({ ...detail, text: '![shot](attachments/shot.png)' });
    await openIssue();
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    const img = screen.getByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toContain('?path=.wick/issues/001-first/attachments/shot.png');
  });

  it('leaves attachment links untouched in a new issue preview', async () => {
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue text' }), {
      target: { value: '![shot](attachments/shot.png)' }
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    const img = screen.getByRole('img', { name: 'shot' });
    expect(img.getAttribute('src')).toBe('attachments/shot.png');
  });

  it('creates on first Attach and saves the inserted image line', async () => {
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue title' }), { target: { value: 'New with shot' } });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Issue text' }), { target: { value: 'Body' } });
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
    const input = document.querySelector('input[type="file"]') as HTMLInputElement;
    Object.defineProperty(input, 'files', {
      value: [new File(['pixels'], 'shot.jpg', { type: 'image/jpeg' })],
      configurable: true
    });
    await fireEvent.change(input);
    await screen.findByAltText('shot.jpg');
    await fireEvent.click(screen.getByRole('button', { name: 'Attach' }));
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
    expect((screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement).value).toContain(
      '![shot](attachments/shot.png)'
    );
  });

  it('clears the picked file after upload so a failed save retry does not upload twice', async () => {
    const textarea = await openIssue();
    const input = document.querySelector('input[type="file"]') as HTMLInputElement;
    Object.defineProperty(input, 'files', {
      value: [new File(['pixels'], 'shot.jpg', { type: 'image/jpeg' })],
      configurable: true
    });
    await fireEvent.change(input);
    await screen.findByAltText('shot.jpg');
    mocks.attachIssueImage.mockResolvedValueOnce({ path: 'attachments/shot.png' });
    mocks.saveIssue.mockRejectedValueOnce(new Error('500 save failed'));
    await fireEvent.click(screen.getByRole('button', { name: 'Attach' }));
    expect(await screen.findByText('500 save failed')).toBeTruthy();
    expect(screen.queryByAltText('shot.jpg')).toBeNull();
    expect(textarea.value).toContain('![shot](attachments/shot.png)');
    mocks.saveIssue.mockResolvedValueOnce({ ...detail, text: textarea.value, version: 'v2' });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(2));
    expect(mocks.attachIssueImage).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('500 save failed')).toBeNull();
  });

  it('hands Back to the panel host and asks before discarding unsaved edits', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    let back: (() => boolean) | null = null;
    const textarea = await openIssue({
      registerback: (handler: (() => boolean) | null) => {
        back = handler;
      }
    });
    expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
    expect(back).toBeTypeOf('function');
    await fireEvent.input(textarea, { target: { value: 'unsaved draft' } });
    expect(back!()).toBe(true);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('textbox', { name: 'Issue text' })).toBe(textarea);
    expect(textarea.value).toBe('unsaved draft');
    confirm.mockReturnValue(true);
    expect(back!()).toBe(true);
    await waitFor(() => expect(screen.getByRole('button', { name: 'New' })).toBeTruthy());
    expect(back!()).toBe(false);
    confirm.mockRestore();
  });

  it('hides status pills in detail and shows no Accept for open issues', async () => {
    await openIssue();
    expect(screen.queryByText('open')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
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
    const textarea = await openIssue();
    expect(screen.queryByText('waiting-approval')).toBeNull();
    expect(textarea.value).toContain('status: waiting-approval');
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    expect(mocks.saveIssue).toHaveBeenCalledWith('p1', '001-first', {
      text: '---\ntitle: Broken thing\nstatus: accepted\n---\n\n## Report\n\nBody\n',
      baseVersion: 'v1'
    });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull());
    expect((screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement).value).toContain('status: accepted');
  });

  it('keeps the standard conflict recovery UI when Accept hits a 409', async () => {
    const waiting = {
      ...detail,
      status: 'waiting-approval',
      text: '---\ntitle: Broken thing\nstatus: waiting-approval\n---\n\n## Report\n\nBody\n'
    };
    mocks.issue.mockResolvedValue(waiting);
    const textarea = await openIssue();
    mocks.saveIssue.mockRejectedValueOnce(new Error('409 conflict'));
    await fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Overwrite with mine' })).toBeTruthy();
    expect(textarea.value).toContain('status: accepted');
    expect(textarea.value).toContain('Body');
  });

  it('renders Markdown and issue OpenUI CodeDiff blocks together in Preview', async () => {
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(screen.getByRole('heading', { name: 'Plan' })).toBeTruthy();
    expect(screen.getByText('Proposed changes')).toBeTruthy();
    expect(screen.getByText('web/src/lib/issues.ts')).toBeTruthy();
    expect(screen.getByText('After the block.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Apply/i })).toBeNull();
    const rows = document.querySelectorAll('[data-testid="code-diff"] [data-diff-line]');
    expect([...rows].some((row) => row.classList.contains('diff-add'))).toBe(true);
    expect([...rows].some((row) => row.classList.contains('diff-del'))).toBe(true);
  });

  it('falls back to raw OpenUI source in Preview for unknown components', async () => {
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '# Heading\n\n```openui\nroot = UnknownWidget("nope")\n```'
    });
    await openIssue();
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(screen.getByRole('heading', { name: 'Heading' })).toBeTruthy();
    expect(screen.getByTestId('openui-raw').textContent).toContain('root = UnknownWidget("nope")');
  });

  it('ActionBar inserts its prompt into the composer without saving the issue', async () => {
    mocks.issue.mockResolvedValue({
      ...detail,
      text: '```openui\nroot = ActionBar([{label: "Insert fix", prompt: "Fix the issue please"}])\n```'
    });
    await openIssue();
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Insert fix' }));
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    await fireEvent.click(screen.getByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.input(screen.getByLabelText('Anything else to clarify?'), { target: { value: 'Keep it small' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    await waitFor(() => expect(mocks.saveIssue).toHaveBeenCalledTimes(1));
    const body = mocks.saveIssue.mock.calls[0][2] as { text: string; baseVersion: string };
    expect(body.baseVersion).toBe('v1');
    expect(body.text).toContain('## Answers');
    expect(body.text).toContain('Grill: Board preview placement');
    expect(body.text).toContain('1. Where should it open?:\n  A · Inline board — In the preview');
    expect(body.text).toContain('Broader clarification:\n  Keep it small');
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    await fireEvent.click(screen.getByRole('button', { name: /Inline board/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send A' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Send all answers' }));
    expect(await screen.findByRole('button', { name: 'Reload (discard mine)' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Edit' }));
    const textarea = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    expect(textarea.value).toContain('## Answers');
    expect(textarea.value).toContain('Grill: Board preview placement');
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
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
    await fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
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

  it('dictates into the new issue title and description', async () => {
    pluginStore.loaded = true;
    pluginStore.plugins = [pluginEntry('plugin.transcribe', true)];
    mocks.transcribe.mockResolvedValueOnce({ text: 'Crash on save' }).mockResolvedValueOnce({ text: 'Steps to reproduce.' });
    vi.stubGlobal('navigator', {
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
    setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New' }));
    const title = screen.getByRole('textbox', { name: 'Issue title' }) as HTMLInputElement;
    const body = screen.getByRole('textbox', { name: 'Issue text' }) as HTMLTextAreaElement;
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue title' }));
    expect((screen.getByRole('button', { name: 'Dictate issue description' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(title.value).toBe('Crash on save'));
    expect(body.value).toBe('');
    await fireEvent.click(screen.getByRole('button', { name: 'Dictate issue description' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop recording' }));
    await waitFor(() => expect(body.value).toBe('Steps to reproduce.'));
    expect(mocks.transcribe).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(body);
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
});
