import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import SessionList from './SessionList.svelte';
import type { SessionStatus } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';

const base = {
  models: [],
  statuses: {},
  onselect: vi.fn(),
  onrename: vi.fn(),
  ondelete: vi.fn()
};

it('shows model, time and status as metadata without a harness color bar', () => {
  const now = Date.now();
  render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Test', model: 'claude-sonnet', createdAt: 0, updatedAt: now }]
  });
  expect(screen.queryByTitle(/Antigravity|pi-rs/)).toBeNull();
  const meta = screen.getByTestId('session-meta');
  expect(meta.querySelector('[data-meta="model"]')?.textContent).toBe('claude-sonnet');
  expect(meta.querySelector('[data-meta="time"]')?.textContent).toBe('now');
  expect(meta.querySelector('[data-meta="status"]')?.textContent).toContain('Idle');
});
it('groups sessions by project, omitting projects with no sessions', () => {
  const now = Date.now();
  render(SessionList, {
    ...base,
    projects: [
      { id: 'p', name: 'Pi Project', root: '/p', tools: [] },
      { id: 'q', name: 'Other Project', root: '/q', tools: [] },
      { id: 'empty', name: 'Empty Project', root: '/empty', tools: [] }
    ],
    projectId: 'p',
    sessions: [
      { id: 'a', projectId: 'p', title: 'In Pi', model: 'x', createdAt: 0, updatedAt: now - 1000 },
      { id: 'b', projectId: 'q', title: 'In Other', model: 'x', createdAt: 0, updatedAt: now - 2000 }
    ],

  });
  const headers = screen.getAllByTestId('project-header').map((el) => el.textContent?.trim());
  expect(headers).toContain('Project · Pi Project');
  expect(headers).toContain('Project · Other Project');
  expect(headers).not.toContain('Project · Empty Project');
  expect(screen.getByText('In Pi')).toBeTruthy();
  expect(screen.getByText('In Other')).toBeTruthy();
});

it('bands: working first, then the last 10 minutes, then the current Project', () => {
  const now = Date.now();
  render(SessionList, {
    ...base,
    projects: [
      { id: 'p', name: 'Pi', root: '/p', tools: [] },
      { id: 'q', name: 'Other', root: '/q', tools: [] }
    ],
    projectId: 'p',
    statuses: { running: 'working' },
    sessions: [
      { id: 'old-other', projectId: 'q', title: 'Old Other', model: 'x', createdAt: 0, updatedAt: 1 },
      { id: 'fresh-other', projectId: 'q', title: 'Fresh Other', model: 'x', createdAt: 0, updatedAt: now - 1000 },
      { id: 'old-pi', projectId: 'p', title: 'Old Pi', model: 'x', createdAt: 0, updatedAt: 2 },
      { id: 'running', projectId: 'q', title: 'Running Other', model: 'x', createdAt: 0, updatedAt: now - 30 * 60 * 1000 }
    ],

  });
  const text = document.body.textContent ?? '';
  expect(screen.getAllByTestId('section-header').map((el) => el.textContent?.trim())).toEqual(['Active · 1', 'Recent · 1']);
  expect(text.indexOf('Running Other')).toBeLessThan(text.indexOf('Fresh Other'));
  expect(text.indexOf('Fresh Other')).toBeLessThan(text.indexOf('Old Pi'));
  expect(screen.queryByText('Old Other')).toBeNull();
});

it('renames on double-click, commits the title on Enter', async () => {
  const onrename = vi.fn();
  render(SessionList, {
    ...base,
    onrename,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Old', model: 'x', createdAt: 0, updatedAt: 0 }],

  });
  await fireEvent.click(screen.getByRole('button', { name: /Old/ }), { detail: 2 });
  const input = screen.getByLabelText('Session title');
  await fireEvent.input(input, { target: { value: 'New' } });
  await fireEvent.keyDown(input, { key: 'Enter' });
  expect(onrename).toHaveBeenCalledWith(expect.objectContaining({ id: 's' }), 'New');
});

it('asks before deleting: Delete key opens the dialog, confirm deletes', async () => {
  const ondelete = vi.fn();
  render(SessionList, {
    ...base,
    ondelete,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Gone', model: 'x', createdAt: 0, updatedAt: 0 }],

  });
  await fireEvent.keyDown(screen.getByRole('button', { name: /Gone/ }), { key: 'Delete' });
  expect(ondelete).not.toHaveBeenCalled();
  await fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
  expect(ondelete).toHaveBeenCalledWith(expect.objectContaining({ id: 's' }));
});

it('shows active working sessions across projects at the top with a working dot', () => {
  render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'Pi', root: '/p', tools: [] }, { id: 'q', name: 'Other', root: '/q', tools: [] }],
    projectId: 'p',
    statuses: { b: 'working' },
    sessions: [
      { id: 'a', projectId: 'p', title: 'In Pi', model: 'x', createdAt: 0, updatedAt: 2 },
      { id: 'b', projectId: 'q', title: 'Working In Other', model: 'x', createdAt: 0, updatedAt: 1 }
    ],

  });
  expect(screen.getByText('Working In Other')).toBeTruthy();
  expect(screen.getByLabelText('Working')).toBeTruthy();
  expect(screen.getByText('In Pi')).toBeTruthy();
});

it("keeps reviewer children after their parent and opens their own Session", async () => {
  const session = { projectId: "p", model: "gemini", createdAt: 1, updatedAt: 1 };
  const onselect = vi.fn();
  const view = render(SessionList, { ...base, onselect, projects: [{ id: "p", name: "P", root: "/p", tools: [] }], projectId: "p",
    sessions: [
      { ...session, id: "child", title: "Spec reviewer", parentId: "main", reviewerRole: "spec", updatedAt: 9 },
      { ...session, id: "w1", title: "Worker", parentId: "main", reviewerRole: "worker", updatedAt: 8 },
      { ...session, id: "s1", title: "Scout", parentId: "main", reviewerRole: "scout", updatedAt: 7 },
      { ...session, id: "main", title: "Main" }
    ] });
  expect(view.container.textContent!.indexOf("Main")).toBeLessThan(view.container.textContent!.indexOf("Spec reviewer"));
  expect(view.container.textContent!.indexOf("Main")).toBeLessThan(view.container.textContent!.indexOf("Worker"));
  expect(view.container.textContent!.indexOf("Main")).toBeLessThan(view.container.textContent!.indexOf("Scout"));
  await fireEvent.click(view.getByText("Spec reviewer"));
  expect(onselect).toHaveBeenCalledWith("child");
  await fireEvent.click(view.getByText("Worker"));
  expect(onselect).toHaveBeenCalledWith("w1");
  await fireEvent.click(view.getByText("Scout"));
  expect(onselect).toHaveBeenCalledWith("s1");
});

it("renders root, Worker and the Worker's Reviewer and marks the root working while only the grandchild runs", () => {
  const now = Date.now();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.spec', kind: 'builtin', enabled: true, devMode: false, active: true,
    state: 'running', generation: 0, error: null, manifest: null
  }];
  try {
    const session = { projectId: "p", model: "gemini", createdAt: 1, updatedAt: now };
    const view = render(SessionList, {
      ...base,
      statuses: { grand: 'working' as const },
      projects: [{ id: "p", name: "P", root: "/p", tools: [] }],
      projectId: "p",
      sessions: [
        { ...session, id: "grand", title: "Spec reviewer", parentId: "worker", reviewerRole: "spec", updatedAt: now },
        { ...session, id: "worker", title: "Worker", parentId: "root", reviewerRole: "worker", updatedAt: now - 1 },
        { ...session, id: "root", title: "Root", updatedAt: now - 2 }
      ],
      builds: new Map([
        ['root', { sessionId: 'root', projectId: 'p', spec: 'demo', total: 4, done: 1, parked: 0, building: true, ageMs: 10 * 60_000 }]
      ])
    });
    const text = view.container.textContent ?? '';
    expect(text.indexOf("Root")).toBeLessThan(text.indexOf("Worker"));
    expect(text.indexOf("Worker")).toBeLessThan(text.indexOf("Spec reviewer"));
    expect(view.getByTestId('build-line').dataset.dimmed).toBe('false');
  } finally {
    pluginStore.loaded = false;
    pluginStore.plugins = [];
  }
});

it('keeps a working subagent with its parent and siblings, foldable and remembered', async () => {
  localStorage.clear();
  const now = Date.now();
  const session = { projectId: 'p', model: 'gemini', createdAt: 1, updatedAt: 1 };
  const props = {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    statuses: { kid: 'working' as const },

    sessions: [
      { ...session, id: 'fam', title: 'Parent', updatedAt: now - 60 * 60 * 1000 },
      { ...session, id: 'kid', title: 'Worker', parentId: 'fam', reviewerRole: 'worker', updatedAt: now },
      { ...session, id: 'sib', title: 'Scout', parentId: 'fam', reviewerRole: 'scout', updatedAt: now - 1 }
    ]
  };
  const view = render(SessionList, props);
  const text = view.container.textContent ?? '';
  expect(view.getAllByTestId('section-header').map((el) => el.textContent?.trim())).toEqual(['Active · 1']);
  expect(text.indexOf('Parent')).toBeLessThan(text.indexOf('Worker'));
  expect(text.indexOf('Worker')).toBeLessThan(text.indexOf('Scout'));

  await fireEvent.click(view.getByRole('button', { name: 'Collapse subagents' }));
  expect(view.queryByText('Worker')).toBeNull();
  expect(view.getByText('Parent')).toBeTruthy();
  view.unmount();

  const again = render(SessionList, props);
  expect(again.queryByText('Worker')).toBeNull();
  await fireEvent.click(again.getByRole('button', { name: 'Expand subagents' }));
  expect(again.getByText('Worker')).toBeTruthy();
});

it('bands a family by its freshest member, not its parent, so it never splits', () => {
  const now = Date.now();
  const session = { projectId: 'p', model: 'x', createdAt: 1, updatedAt: 1 };
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [
      { ...session, id: 'stale', title: 'Stale parent' },
      { ...session, id: 'fresh', title: 'Fresh child', parentId: 'stale', updatedAt: now - 1000 }
    ],

  });
  expect(view.getAllByTestId('section-header').map((el) => el.textContent?.trim())).toEqual([
    'Recent · 1'
  ]);
  expect(view.getByText('Stale parent')).toBeTruthy();
  expect(view.getByText('Fresh child')).toBeTruthy();
});

it('does not repeat Goldfish in the badge when the title already names it', () => {
  const now = Date.now();
  const session = { projectId: 'p', model: 'gemini', createdAt: 1, updatedAt: now };
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',

    sessions: [
      { ...session, id: 'main', title: 'Main' },
      { ...session, id: 'g1', title: 'Goldfish (elephant)', parentId: 'main', reviewerRole: 'goldfish' },
      { ...session, id: 'g2', title: 'Reviewer', parentId: 'main', reviewerRole: 'goldfish' },
      { ...session, id: 's1', title: 'Scout', parentId: 'main', reviewerRole: 'scout' }
    ]
  });
  const badges = view.getAllByText('Goldfish');
  expect(badges).toHaveLength(1);
  expect(badges[0].closest('.row')?.textContent).toContain('Reviewer');
});
it('shows the build line under the Session that builds a spec, not inside its button', () => {
  const now = Date.now();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.spec', kind: 'builtin', enabled: true, devMode: false, active: true,
    state: 'running', generation: 0, error: null, manifest: null
  }];
  try {
    const view = render(SessionList, {
      ...base,
      projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
      projectId: 'p',

      sessions: [
        { id: 's', projectId: 'p', title: 'Building', model: 'x', createdAt: 0, updatedAt: now },
        { id: 't', projectId: 'p', title: 'Plain', model: 'x', createdAt: 0, updatedAt: now - 1 }
      ],
      builds: new Map([
        [
          's',
          { sessionId: 's', projectId: 'p', spec: 'demo', total: 4, done: 1, parked: 0, building: true, ageMs: 1000 }
        ]
      ])
    });
    const link = view.getByRole('link', { name: 'Spec demo: 1 of 4 done' });
    expect(link.getAttribute('href')).toBe('/p/p/s/s/spec');
    expect(link.closest('button')).toBeNull();
    expect(view.getAllByRole('link', { name: /^Spec / })).toHaveLength(1);
    const row = view.getByText('Building').closest('button')!;
    const wrapper = row.parentElement?.parentElement;
    expect(wrapper?.className).toContain('flex-col');
    expect(wrapper?.contains(link)).toBe(true);
  } finally {
    pluginStore.loaded = false;
    pluginStore.plugins = [];
  }
});

it('renders no build line for a Session without a link', () => {
  const now = Date.now();
  render(SessionList, {
    ...base,


    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',

    sessions: [{ id: 's', projectId: 'p', title: 'Plain', model: 'x', createdAt: 0, updatedAt: now }]
  });
  expect(screen.queryByRole('link', { name: /^Spec / })).toBeNull();
});

it('hides the build line when plugin.spec is disabled', () => {
  const now = Date.now();
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.spec', kind: 'builtin', enabled: false, devMode: false, active: false,
    state: 'idle', generation: 0, error: null, manifest: null
  }];
  try {
    render(SessionList, {
      ...base,
      projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
      projectId: 'p',
      sessions: [{ id: 's', projectId: 'p', title: 'Building', model: 'x', createdAt: 0, updatedAt: now }],
      builds: new Map([
        ['s', { sessionId: 's', projectId: 'p', spec: 'demo', total: 4, done: 1, parked: 0, building: true, ageMs: 1000 }]
      ])
    });
    expect(screen.queryByRole('link', { name: /^Spec / })).toBeNull();
  } finally {
    pluginStore.loaded = false;
    pluginStore.plugins = [];
  }
});


it('shows how long ago a Session ran and on which model, and names a failed one', () => {
  render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    statuses: { s: 'failed' },
    sessions: [{ id: 's', projectId: 'p', title: 'Broke', model: 'opus', createdAt: 0, updatedAt: Date.now() - 2 * 60 * 60 * 1000 }]
  });
  const meta = screen.getByTestId('session-meta');
  expect(meta.querySelector('[data-meta="model"]')?.textContent).toBe('opus');
  expect(meta.querySelector('[data-meta="time"]')?.textContent).toBe('2h ago');
  expect(meta.querySelector('[data-meta="status"]')?.textContent).toContain('Failed');
});

const sidebar = {
  ...base,
  compact: true,
  projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
  projectId: 'p'
};

it('searches the compact sidebar by title, model and Project name', async () => {
  const now = Date.now();
  const view = render(SessionList, {
    ...sidebar,
    sessions: [
      { id: 'a', projectId: 'p', title: 'Auth refactor', model: 'sonnet', createdAt: 0, updatedAt: now },
      { id: 'b', projectId: 'p', title: 'Billing fix', model: 'gpt-5', createdAt: 0, updatedAt: now - 1 }
    ]
  });
  const search = view.getByLabelText('Search sessions');
  await fireEvent.input(search, { target: { value: 'auth' } });
  expect(view.getByText('Auth refactor')).toBeTruthy();
  expect(view.queryByText('Billing fix')).toBeNull();
  await fireEvent.input(search, { target: { value: 'gpt' } });
  expect(view.queryByText('Auth refactor')).toBeNull();
  expect(view.getByText('Billing fix')).toBeTruthy();
  await fireEvent.input(search, { target: { value: '' } });
  expect(view.getByText('Billing fix')).toBeTruthy();
});

it('filters the compact sidebar by status and time, keeping a family whole', async () => {
  const now = Date.now();
  const session = { projectId: 'p', model: 'x', createdAt: 0 };
  const view = render(SessionList, {
    ...sidebar,
    statuses: { kid: 'working' },
    sessions: [
      { ...session, id: 'fam', title: 'Family', updatedAt: now - 60 * 60 * 1000 },
      { ...session, id: 'kid', title: 'Child', parentId: 'fam', updatedAt: now },
      { ...session, id: 'old', title: 'Ancient', updatedAt: now - 8 * 24 * 60 * 60 * 1000 }
    ]
  });
  expect(view.getByText('Ancient')).toBeTruthy();
  await fireEvent.click(view.getByRole('radio', { name: '10m' }));
  expect(view.queryByText('Ancient')).toBeNull();
  expect(view.getByText('Family')).toBeTruthy();
  expect(view.getByText('Child')).toBeTruthy();
  await fireEvent.click(view.getByRole('radio', { name: 'All' }));
  expect(view.getByText('Ancient')).toBeTruthy();
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  expect(view.getByText('Child')).toBeTruthy();
  expect(view.queryByText('Ancient')).toBeNull();
});

it('explains an empty filter result and lets you clear it', async () => {
  const view = render(SessionList, {
    ...sidebar,
    sessions: [{ id: 'a', projectId: 'p', title: 'One', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  const search = view.getByLabelText('Search sessions');
  await fireEvent.input(search, { target: { value: 'zzz' } });
  const title = view.getByText('No Sessions match');
  expect(title.closest('[data-empty-state]')?.querySelector('svg')).toBeTruthy();
  expect(view.queryByText('No Sessions match.')).toBeNull();
  await fireEvent.click(view.getByRole('button', { name: 'Clear filters' }));
  expect((search as HTMLInputElement).value).toBe('');
  expect(view.getByText('One')).toBeTruthy();
});

it('searches and filters the full-page Sessions tab, not just the sidebar', async () => {
  const now = Date.now();
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [
      { id: 'a', projectId: 'p', title: 'Auth refactor', model: 'sonnet', createdAt: 0, updatedAt: now },
      { id: 'b', projectId: 'p', title: 'Billing fix', model: 'gpt-5', createdAt: 0, updatedAt: now - 8 * 24 * 60 * 60 * 1000 }
    ]
  });
  const search = view.getByLabelText('Search sessions');
  await fireEvent.input(search, { target: { value: 'billing' } });
  expect(view.getByText('Billing fix')).toBeTruthy();
  expect(view.queryByText('Auth refactor')).toBeNull();
  await fireEvent.input(search, { target: { value: '' } });
  await fireEvent.click(view.getByRole('radio', { name: 'Today' }));
  expect(view.getByText('Auth refactor')).toBeTruthy();
  expect(view.queryByText('Billing fix')).toBeNull();
});

it('offers rename, copy link and delete from the Session row menu', async () => {
  const writeText = vi.fn();
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  const ondelete = vi.fn();
  const view = render(SessionList, {
    ...base,
    ondelete,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Menu', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  await fireEvent.click(view.getByRole('button', { name: 'Session actions' }));
  expect(view.getByRole('menuitem', { name: 'Copy link' })).toBeTruthy();
  await fireEvent.click(view.getByRole('menuitem', { name: 'Rename' }));
  const input = view.getByLabelText('Session title');
  expect((input as HTMLInputElement).value).toBe('Menu');
  await fireEvent.keyDown(input, { key: 'Escape' });
  await fireEvent.click(view.getByRole('button', { name: 'Session actions' }));
  await fireEvent.click(view.getByRole('menuitem', { name: 'Copy link' }));
  expect(writeText).toHaveBeenCalledWith(expect.stringContaining('/p/p/s/s'));
  await fireEvent.click(view.getByRole('button', { name: 'Session actions' }));
  await fireEvent.click(view.getByRole('menuitem', { name: 'Delete' }));
  await fireEvent.click(view.getByRole('button', { name: 'Delete' }));
  expect(ondelete).toHaveBeenCalledWith(expect.objectContaining({ id: 's' }));
});


it('shows the model name without its provider prefix', () => {
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [
      { id: 's', projectId: 'p', title: 'Slug', model: 'opencode-go/deepseek-v4.1-flash', createdAt: 0, updatedAt: Date.now() }
    ]
  });
  const meta = view.getByTestId('session-meta');
  expect(meta.querySelector('[data-meta="model"]')?.textContent).toBe('deepseek-v4.1-flash');
  expect(meta.querySelector('[data-meta="time"]')?.textContent).toBe('now');
  expect(view.queryByText(/opencode-go/)).toBeNull();
});

it('opens the command palette from the compact search bar', async () => {
  const onpalette = vi.fn();
  const view = render(SessionList, {
    ...sidebar,
    onpalette,
    sessions: [{ id: 'a', projectId: 'p', title: 'One', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  await fireEvent.click(view.getByRole('button', { name: 'Command palette' }));
  expect(onpalette).toHaveBeenCalledTimes(1);
});
it('renders phone Sessions as calm cards with a visible actions trigger', () => {
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Card', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  const card = view.container.querySelector('.row')!;
  expect(card.className).toContain('rounded-xl bg-surface-1/60');
  expect(card.className).toContain('active:scale-[0.98]');
  expect(screen.getByRole('button', { name: 'Session actions' }).className).toContain('size-8');
  const trigger = screen.getByRole('button', { name: 'Session actions' });
  expect(trigger.className).toContain('[@media(hover:none)]:opacity-100');
  const meta = view.getByTestId('session-meta');
  expect(meta.querySelector('[data-meta="model"]')?.textContent).toBe('x');
  expect(meta.querySelector('[data-meta="time"]')?.textContent).toBe('now');
});

it('marks a subagent card with a hairline indent on phones', () => {
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [
      { id: 'parent', projectId: 'p', title: 'Lead', model: 'x', createdAt: 0, updatedAt: Date.now() },
      { id: 'child', projectId: 'p', title: 'Worker', model: 'x', parentId: 'parent', createdAt: 1, updatedAt: Date.now() }
    ] as never
  });
  const child = view.getByText('Worker').closest('.row')!;
  expect(child.className).toContain('border-l');
  expect(child.className).toContain('pl-3');
});

it('virtualizes long session lists instead of mounting every row', async () => {
  const now = Date.now();
  const sessions = Array.from({ length: 60 }, (_, index) => ({
    id: `s${index}`,
    projectId: 'p',
    title: `Session ${index}`,
    model: 'x',
    createdAt: 0,
    updatedAt: now - index * 1000
  }));
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions
  });
  await waitFor(() => expect(view.container.querySelectorAll('.row').length).toBeGreaterThan(0));
  const mounted = view.container.querySelectorAll('.row').length;
  expect(mounted).toBeLessThan(60);
  expect(mounted).toBeGreaterThan(4);
});

it('loads more sessions only after scrolling near the bottom', async () => {
  const now = Date.now();
  const onloadmore = vi.fn();
  const sessions = Array.from({ length: 10 }, (_, index) => ({
    id: `s${index}`,
    projectId: 'p',
    title: `Session ${index}`,
    model: 'x',
    createdAt: 0,
    updatedAt: now - index * 1000
  }));
  const view = render(SessionList, {
    ...sidebar,
    sessions,
    hasMore: true,
    loadingMore: false,
    totalCount: 42,
    onloadmore
  });
  await waitFor(() => expect(view.container.querySelectorAll('.row').length).toBeGreaterThan(0));
  expect(onloadmore).not.toHaveBeenCalled();
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  Object.defineProperty(viewport, 'scrollHeight', { configurable: true, value: 1200 });
  Object.defineProperty(viewport, 'clientHeight', { configurable: true, value: 600 });
  Object.defineProperty(viewport, 'scrollTop', { configurable: true, writable: true, value: 0 });
  await fireEvent.scroll(viewport);
  expect(onloadmore).not.toHaveBeenCalled();
  viewport.scrollTop = 700;
  await fireEvent.scroll(viewport);
  expect(onloadmore).toHaveBeenCalledTimes(1);
});

it('offers a Load more button and reports the loaded count', async () => {
  const onloadmore = vi.fn();
  const view = render(SessionList, {
    ...sidebar,
    sessions: [{ id: 's', projectId: 'p', title: 'Only one', model: 'x', createdAt: 0, updatedAt: Date.now() }],
    hasMore: true,
    loadingMore: false,
    totalCount: 1114,
    onloadmore
  });
  await waitFor(() => expect(view.getByTestId('session-loader')).toBeTruthy());
  expect(view.getByText('Showing 1 of 1,114')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: 'Load more' }));
  expect(onloadmore).toHaveBeenCalledTimes(1);
});

it('notifies server-backed filter changes once and debounces search', async () => {
  const onfilterchange = vi.fn();
  const view = render(SessionList, {
    ...sidebar,
    sessions: [{ id: 's', projectId: 'p', title: 'Only one', model: 'x', createdAt: 0, updatedAt: Date.now() }],
    onfilterchange
  });
  expect(onfilterchange).not.toHaveBeenCalled();
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  expect(onfilterchange).toHaveBeenCalledTimes(1);
  expect(onfilterchange).toHaveBeenLastCalledWith({ q: '', activeOnly: true });
  await new Promise((resolve) => setTimeout(resolve, 220));
  expect(onfilterchange).toHaveBeenCalledTimes(1);
  await fireEvent.input(view.getByLabelText('Search sessions'), { target: { value: 'older' } });
  await waitFor(() => expect(onfilterchange).toHaveBeenLastCalledWith({ q: 'older', activeOnly: true }));
  expect(onfilterchange).toHaveBeenCalledTimes(2);
});

type RowAnimateCall = {
  target: Element;
  keyframes: Keyframe[] | PropertyIndexedKeyframes | null;
  options: number | KeyframeAnimationOptions | undefined;
};
const rowAnimateCalls = () => (Element.prototype.animate as unknown as { calls: RowAnimateCall[] }).calls;
const motionTokens = ['--dur-standard', '--ease-out-expo', '--ease-smooth'];
const setFlipTokens = () => {
  const root = document.documentElement.style;
  root.setProperty('--dur-standard', '240ms');
  root.setProperty('--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)');
  root.setProperty('--ease-smooth', 'cubic-bezier(0.22, 1, 0.36, 1)');
};
afterEach(() => {
  sessionStorage.clear();
  for (const name of motionTokens) document.documentElement.style.removeProperty(name);
});
const installFlipGeometry = () => {
  const baseRect = HTMLElement.prototype.getBoundingClientRect;
  const baseWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth')!;
  const baseHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientHeight')!;
  const computed = window.getComputedStyle.bind(window);
  vi.stubGlobal('getComputedStyle', (el: Element) => {
    const real = computed(el);
    return {
      transform: 'none',
      transformOrigin: '0px 0px',
      zoom: '1',
      position: 'relative',
      width: '300px',
      height: '40px',
      getPropertyValue: (name: string) => real.getPropertyValue(name)
    };
  });
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.dataset.rowKind ? 300 : baseWidth.get!.call(this);
  });
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockImplementation(function (this: HTMLElement) {
    return this.dataset.rowKind ? 40 : baseHeight.get!.call(this);
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    if (!this.dataset.rowKind) return baseRect.call(this);
    const rows = Array.from(document.querySelectorAll<HTMLElement>('[data-row-kind]'));
    const top = rows.indexOf(this) * 100;
    return { x: 0, y: top, top, left: 0, right: 300, bottom: top + 40, width: 300, height: 40, toJSON: () => ({}) } as DOMRect;
  });
};
const hasTranslateKeyframe = (keyframes: RowAnimateCall['keyframes']) =>
  Array.isArray(keyframes) && keyframes.some((frame) => typeof frame.transform === 'string' && frame.transform.includes('translate('));

it('wraps every virtual row kind in an inner FLIP surface inside its virtual slot', async () => {
  setFlipTokens();
  const now = Date.now();
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    statuses: { a: 'working' },
    hasMore: true,
    sessions: [
      { id: 'a', projectId: 'p', title: 'Active row', model: 'x', createdAt: 0, updatedAt: now - 60_000 },
      { id: 'b', projectId: 'p', title: 'Recent row', model: 'x', createdAt: 0, updatedAt: now - 1000 }
    ]
  });
  await waitFor(() => expect(view.container.querySelectorAll('[data-row-kind]').length).toBeGreaterThanOrEqual(7));
  const wrappers = Array.from(view.container.querySelectorAll<HTMLElement>('[data-row-kind]'));
  expect(new Set(wrappers.map((el) => el.dataset.rowKind))).toEqual(new Set(['band', 'project', 'session', 'loader']));
  for (const wrapper of wrappers) {
    const slot = wrapper.parentElement!;
    expect(slot.style.transform).toContain('translateY(');
    expect(slot.hasAttribute('data-index')).toBe(true);
    expect(wrapper.className).toContain('flex-col');
  }
});

it('FLIP-animates reordered band, project, session and loader rows on their inner wrappers', async () => {
  setFlipTokens();
  installFlipGeometry();
  const now = Date.now();
  const first = { id: 'a', projectId: 'p', title: 'Active row', model: 'x', createdAt: 0, updatedAt: now - 60_000 };
  const second = { id: 'b', projectId: 'p', title: 'Recent row', model: 'x', createdAt: 0, updatedAt: now - 1000 };
  const props = {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    hasMore: true,
    sessions: [second, first]
  };
  const view = render(SessionList, props);
  await waitFor(() => expect(view.container.querySelectorAll('[data-row-kind]').length).toBeGreaterThanOrEqual(5));
  const before = rowAnimateCalls().length;
  await view.rerender({ ...props, statuses: { b: 'working' } });
  await waitFor(() => expect(view.container.querySelectorAll('[data-row-kind]').length).toBeGreaterThanOrEqual(7));
  await waitFor(() => expect(rowAnimateCalls().slice(before).some((call) => hasTranslateKeyframe(call.keyframes))).toBe(true));
  const flippedKinds = new Set(
    rowAnimateCalls()
      .slice(before)
      .filter((call) => hasTranslateKeyframe(call.keyframes))
      .map((call) => (call.target as HTMLElement).dataset?.rowKind)
      .filter(Boolean)
  );
  expect(flippedKinds).toEqual(new Set(['band', 'project', 'session', 'loader']));
});

it('suppresses row enter animations on initial mount and while scrolling', async () => {
  setFlipTokens();
  installFlipGeometry();
  const now = Date.now();
  const first = { id: 'a', projectId: 'p', title: 'First row', model: 'x', createdAt: 0, updatedAt: now - 1000 };
  const second = { id: 'b', projectId: 'p', title: 'Second row', model: 'x', createdAt: 0, updatedAt: now - 2000 };
  const props = {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [first, second]
  };
  const view = render(SessionList, props);
  await waitFor(() => expect(view.container.querySelectorAll('[data-row-kind]').length).toBeGreaterThanOrEqual(4));
  await Promise.resolve();
  expect(rowAnimateCalls().filter((call) => (call.target as HTMLElement).dataset?.rowKind)).toHaveLength(0);
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  Object.defineProperty(viewport, 'scrollTop', { configurable: true, writable: true, value: 10 });
  await fireEvent.scroll(viewport);
  const before = rowAnimateCalls().length;
  const third = { id: 'c', projectId: 'p', title: 'New row', model: 'x', createdAt: 0, updatedAt: now - 3000 };
  await view.rerender({ ...props, sessions: [first, second, third] });
  const newRow = view.getByText('New row').closest<HTMLElement>('[data-row-kind]')!;
  expect(newRow).toBeTruthy();
  await Promise.resolve();
  await Promise.resolve();
  expect(rowAnimateCalls().slice(before).some((call) => call.target === newRow)).toBe(false);
});
it('fades in filtered rows when a sidebar filter changes', async () => {
  setFlipTokens();
  installFlipGeometry();
  const now = Date.now();
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    statuses: { a: 'working' },
    sessions: [
      { id: 'a', projectId: 'p', title: 'Working row', model: 'x', createdAt: 0, updatedAt: now - 1000 },
      { id: 'b', projectId: 'p', title: 'Idle row', model: 'x', createdAt: 0, updatedAt: now - 2000 }
    ]
  });
  await waitFor(() => expect(view.getByText('Idle row')).toBeTruthy());
  await new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
  const before = rowAnimateCalls().length;
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  expect(view.getByText('Working row')).toBeTruthy();
  expect(view.queryByText('Idle row')).toBeNull();
  await waitFor(() =>
    expect(rowAnimateCalls().slice(before).some((call) => (call.target as HTMLElement).dataset?.rowKind === 'session')).toBe(true)
  );
});

it('shows a matched loading skeleton before sessions arrive', async () => {
  const view = render(SessionList, { ...sidebar, loading: true, sessions: [] });
  expect(view.getByRole('status', { name: 'Loading sessions' })).toBeTruthy();
  expect(view.queryByText('No Sessions yet')).toBeNull();
  expect(view.queryByText('No Sessions match')).toBeNull();
  await view.rerender({
    ...sidebar,
    loading: false,
    sessions: [{ id: 'a', projectId: 'p', title: 'Loaded', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  expect(view.getByText('Loaded')).toBeTruthy();
  expect(view.queryByRole('status', { name: 'Loading sessions' })).toBeNull();
});

it('offers New session from an empty session list', async () => {
  const onnew = vi.fn();
  const view = render(SessionList, { ...sidebar, sessions: [], onnew });
  const title = view.getByText('No Sessions yet');
  expect(title.closest('[data-empty-state]')?.querySelector('svg')).toBeTruthy();
  expect(view.getByText('Start one with New session.')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: 'New session' }));
  expect(onnew).toHaveBeenCalledTimes(1);
});

it('resets the selected status filter when clearing an empty result', async () => {
  const view = render(SessionList, {
    ...sidebar,
    sessions: [{ id: 'old', projectId: 'p', title: 'Old one', model: 'x', createdAt: 0, updatedAt: 0 }]
  });
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  expect(await view.findByText('No Sessions match')).toBeTruthy();
  await fireEvent.click(view.getByRole('button', { name: 'Clear filters' }));
  expect(view.getByRole('radio', { name: 'All' }).getAttribute('aria-checked')).toBe('true');
  expect(view.getByText('Old one')).toBeTruthy();
});

it('distinguishes duplicate titles with short ids and metadata', () => {
  const now = Date.now();
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [
      { id: 'same-1111', projectId: 'p', title: 'Same title', model: 'opus', createdAt: 0, updatedAt: now },
      { id: 'same-2222', projectId: 'p', title: 'Same title', model: 'sonnet', createdAt: 0, updatedAt: now - 60_000 }
    ]
  });
  expect(view.getAllByText('Same title')).toHaveLength(2);
  expect(view.getAllByTestId('session-duplicate-id').map((el) => el.textContent?.trim())).toEqual(['#1111', '#2222']);
  const models = view.getAllByTestId('session-meta').map((el) => el.querySelector('[data-meta="model"]')?.textContent);
  expect(models).toEqual(['opus', 'sonnet']);
});

it('filters Active locally even before server filter results arrive', async () => {
  const onfilterchange = vi.fn();
  const now = Date.now();
  const view = render(SessionList, {
    ...sidebar,
    statuses: { work: 'working' },
    sessions: [
      { id: 'work', projectId: 'p', title: 'Working one', model: 'x', createdAt: 0, updatedAt: now },
      { id: 'idle', projectId: 'p', title: 'Idle one', model: 'x', createdAt: 0, updatedAt: now - 1 }
    ],
    onfilterchange
  });
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  expect(view.getByText('Working one')).toBeTruthy();
  expect(view.queryByText('Idle one')).toBeNull();
  expect(view.getByTestId('section-header').textContent).toContain('Active · 1');
  expect(onfilterchange).toHaveBeenLastCalledWith({ q: '', activeOnly: true });
});

it('offers a clear button for the search query', async () => {
  const view = render(SessionList, {
    ...sidebar,
    sessions: [{ id: 'a', projectId: 'p', title: 'One', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  const search = view.getByLabelText('Search sessions');
  expect(view.queryByRole('button', { name: 'Clear search' })).toBeNull();
  await fireEvent.input(search, { target: { value: 'zzz' } });
  await fireEvent.click(view.getByRole('button', { name: 'Clear search' }));
  expect((search as HTMLInputElement).value).toBe('');
  expect(view.getByText('One')).toBeTruthy();
});

it('reveals laptop row actions on hover or focus instead of showing them on every card', () => {
  const view = render(SessionList, {
    ...base,
    projects: [{ id: 'p', name: 'P', root: '/p', tools: [] }],
    projectId: 'p',
    sessions: [{ id: 's', projectId: 'p', title: 'Card', model: 'x', createdAt: 0, updatedAt: Date.now() }]
  });
  const trigger = view.getByRole('button', { name: 'Session actions' });
  expect(trigger.className).toContain('opacity-0');
  expect(trigger.className).toContain('group-hover:opacity-100');
  expect(trigger.className).toContain('focus-visible:opacity-100');
  expect(trigger.className).toContain('[@media(hover:none)]:opacity-100');
});

it('restores filter, query and scroll position when returning to the list', async () => {
  const key = 'wick-loop:session-list:compact:p';
  sessionStorage.setItem(key, JSON.stringify({ filter: 'active', query: 'Working', scrollTop: 420 }));
  const writes: number[] = [];
  const originalSetItem = sessionStorage.setItem.bind(sessionStorage);
  const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(function (this: Storage, k, value) {
    if (k === key) writes.push((JSON.parse(String(value)) as { scrollTop: number }).scrollTop);
    originalSetItem(k, value);
  });
  const now = Date.now();
  const view = render(SessionList, {
    ...sidebar,
    statuses: { work: 'working', other: 'working' },
    sessions: [
      { id: 'work', projectId: 'p', title: 'Working one', model: 'x', createdAt: 0, updatedAt: now },
      { id: 'other', projectId: 'p', title: 'Other work', model: 'x', createdAt: 0, updatedAt: now - 1 },
      { id: 'idle', projectId: 'p', title: 'Idle one', model: 'x', createdAt: 0, updatedAt: now - 2 }
    ]
  });
  expect(view.getByRole('radio', { name: 'Active' }).getAttribute('aria-checked')).toBe('true');
  expect((view.getByLabelText('Search sessions') as HTMLInputElement).value).toBe('Working');
  expect(view.getByText('Working one')).toBeTruthy();
  expect(view.queryByText('Other work')).toBeNull();
  expect(view.queryByText('Idle one')).toBeNull();
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  await waitFor(() => expect(writes.length).toBeGreaterThan(0));
  expect(writes[0]).toBe(420);
  await waitFor(() => expect(viewport.scrollTop).toBe(420));
  await waitFor(() => {
    const saved = JSON.parse(sessionStorage.getItem(key)!) as { filter: string; query: string; scrollTop: number };
    expect(saved).toEqual({ filter: 'active', query: 'Working', scrollTop: 420 });
  });
  spy.mockRestore();
});

it('persists filter, query and scroll after interactions', async () => {
  const key = 'wick-loop:session-list:compact:p';
  const now = Date.now();
  const view = render(SessionList, {
    ...sidebar,
    statuses: { work: 'working' },
    sessions: [
      { id: 'work', projectId: 'p', title: 'Working one', model: 'x', createdAt: 0, updatedAt: now },
      { id: 'idle', projectId: 'p', title: 'Idle one', model: 'x', createdAt: 0, updatedAt: now - 1 }
    ]
  });
  await waitFor(() => expect(sessionStorage.getItem(key)).not.toBeNull());
  await fireEvent.click(view.getByRole('radio', { name: 'Active' }));
  await waitFor(() => expect(JSON.parse(sessionStorage.getItem(key)!).filter).toBe('active'));
  await fireEvent.input(view.getByLabelText('Search sessions'), { target: { value: 'Working' } });
  await waitFor(() => expect(JSON.parse(sessionStorage.getItem(key)!).query).toBe('Working'));
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  viewport.scrollTop = 180;
  await fireEvent.scroll(viewport);
  await waitFor(() => expect(JSON.parse(sessionStorage.getItem(key)!).scrollTop).toBe(180));
});

it('keeps saved scroll while loading and restores it once sessions render', async () => {
  const key = 'wick-loop:session-list:compact:p';
  const saved = JSON.stringify({ filter: '7d', query: 'Working', scrollTop: 420 });
  sessionStorage.setItem(key, saved);
  const now = Date.now();
  const props = {
    ...sidebar,
    statuses: { work: 'working' } as Record<string, SessionStatus>,
    sessions: [
      { id: 'work', projectId: 'p', title: 'Working one', model: 'x', createdAt: 0, updatedAt: now },
      { id: 'idle', projectId: 'p', title: 'Idle one', model: 'x', createdAt: 0, updatedAt: now - 1 }
    ]
  };
  const view = render(SessionList, { ...props, loading: true, sessions: [] });
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(JSON.parse(sessionStorage.getItem(key)!).scrollTop).toBe(420);
  expect(JSON.parse(sessionStorage.getItem(key)!).query).toBe('Working');
  await view.rerender({ ...props, loading: false });
  expect(view.getByRole('radio', { name: '7d' }).getAttribute('aria-checked')).toBe('true');
  expect((view.getByLabelText('Search sessions') as HTMLInputElement).value).toBe('Working');
  expect(view.getByText('Working one')).toBeTruthy();
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  await waitFor(() => expect(viewport.scrollTop).toBe(420));
});

it('restores saved state when projectId resolves after mount', async () => {
  const key = 'wick-loop:session-list:compact:p';
  sessionStorage.setItem(key, JSON.stringify({ filter: 'active', query: 'Working', scrollTop: 420 }));
  const now = Date.now();
  const props = {
    ...sidebar,
    projectId: null,
    statuses: { work: 'working' } as Record<string, SessionStatus>,
    sessions: [
      { id: 'work', projectId: 'p', title: 'Working one', model: 'x', createdAt: 0, updatedAt: now },
      { id: 'idle', projectId: 'p', title: 'Idle one', model: 'x', createdAt: 0, updatedAt: now - 1 }
    ]
  };
  const view = render(SessionList, { ...props, loading: true });
  await view.rerender({ ...props, projectId: 'p', loading: true });
  await view.rerender({ ...props, projectId: 'p', loading: false });
  expect(view.getByRole('radio', { name: 'Active' }).getAttribute('aria-checked')).toBe('true');
  expect((view.getByLabelText('Search sessions') as HTMLInputElement).value).toBe('Working');
  expect(view.getByText('Working one')).toBeTruthy();
  expect(view.queryByText('Idle one')).toBeNull();
  const viewport = view.container.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]')!;
  await waitFor(() => expect(viewport.scrollTop).toBe(420));
});

it('restores and emits a saved query even when no loaded session matches', async () => {
  const key = 'wick-loop:session-list:compact:p';
  sessionStorage.setItem(key, JSON.stringify({ filter: 'all', query: 'NoSuchThing', scrollTop: 120 }));
  const onfilterchange = vi.fn();
  const now = Date.now();
  const view = render(SessionList, {
    ...sidebar,
    onfilterchange,
    sessions: [
      { id: 'a', projectId: 'p', title: 'One', model: 'x', createdAt: 0, updatedAt: now }
    ]
  });
  expect((view.getByLabelText('Search sessions') as HTMLInputElement).value).toBe('NoSuchThing');
  expect(view.getByText('No Sessions match')).toBeTruthy();
  await waitFor(() => expect(onfilterchange).toHaveBeenCalledWith({ q: 'NoSuchThing' }));
  expect(onfilterchange).toHaveBeenCalledTimes(1);
});
