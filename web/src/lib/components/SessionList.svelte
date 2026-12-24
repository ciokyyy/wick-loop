<script lang="ts">
  import type { BuildSummary, Model, Project, Session, SessionStatus } from '$lib/api/types';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { ScrollArea, ScrollAreaContent, ScrollAreaScrollbar, ScrollAreaThumb, ScrollAreaViewport } from '@ui-sdk/svelte/scroll-area';
  import { arrive, fadeAt, flipAnimation, flipReady } from '$lib/motion';
  import { cn } from '$lib/utils';
  import BuildLine from './BuildLine.svelte';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { sessionPath, specPath } from '$lib/route';
  import { holdToLift } from '$lib/hold';
  import * as AlertDialog from './ui/alert-dialog';
  import { Menu, MenuContent, MenuItem, MenuItemIcon, MenuTrigger } from '@ui-sdk/svelte/menu';
  import { toast } from '$lib/toast';
  import Copy from '@lucide/svelte/icons/copy';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import X from '@lucide/svelte/icons/x';
  import MessageSquarePlus from '@lucide/svelte/icons/message-square-plus';
  import SearchX from '@lucide/svelte/icons/search-x';
  import EmptyState from './EmptyState.svelte';
  import Segmented from './ui/segmented.svelte';

  let {
    projects,
    projectId = null,
    models = [],
    sessions,
    statuses,
    builds = new Map<string, BuildSummary>(),
    onselect,
    onrename,
    ondelete,
    compact = false,
    onpalette = undefined,
    selectedId = null,
    hasMore = false,
    loadingMore = false,
    loading = false,
    totalCount = null,
    onloadmore = undefined,
    onfilterchange = undefined,
    onnew = undefined
  }: {
    projects: Project[];
    projectId?: string | null;
    models?: Model[];
    sessions: Session[];
    statuses: Record<string, SessionStatus>;
    builds?: Map<string, BuildSummary>;
    onselect: (id: string) => void;
    onrename: (session: Session, title: string) => void;
    ondelete: (session: Session) => void;
    compact?: boolean;
    onpalette?: () => void;
    selectedId?: string | null;
    hasMore?: boolean;
    loadingMore?: boolean;
    loading?: boolean;
    totalCount?: number | null;
    onloadmore?: () => void;
    onfilterchange?: (next: { q: string; sinceMs?: number; activeOnly?: boolean }) => void;
    onnew?: () => void;
  } = $props();

  const statusWord: Record<SessionStatus, string> = {
    idle: 'Idle',
    working: 'Working',
    failed: 'Failed',
    paused: 'Paused'
  };
  const statusOf = (id: string): SessionStatus => statuses[id] ?? 'idle';
  const descendants = (rootId: string, pool: Session[]): Session[] => {
    const out: Session[] = [];
    const seen = new Set([rootId]);
    const queue = [rootId];
    while (queue.length) {
      const parent = queue.shift()!;
      for (const session of pool) {
        if (session.parentId !== parent || seen.has(session.id)) continue;
        seen.add(session.id);
        out.push(session);
        queue.push(session.id);
      }
    }
    return out;
  };
  const works = (session: Session) =>
    statusOf(session.id) === 'working' ||
    descendants(session.id, sessions).some((child) => statusOf(child.id) === 'working');
  const modelName = (model: string) =>
    models.find((entry) => entry.id === model)?.label ?? model.split('/').pop() ?? model;
  type Family = {
    id: string;
    parent: Session;
    children: Session[];
    working: boolean;
    updatedAt: number;
  };
  type Row = { session: Session; parent: boolean; last?: boolean };
  type ProjectGroup = {
    project: Project;
    families: Family[];
  };
  type Band = {
    key: string;
    label: string | null;
    count: number;
    groups: ProjectGroup[];
  };
  type TimeFilter = 'all' | 'active' | '10m' | 'today' | '7d';
  const FILTERS: { key: TimeFilter; label: string }[] = [
    { key: 'all', label: 'All' },
    { key: 'active', label: 'Active' },
    { key: '10m', label: '10m' },
    { key: 'today', label: 'Today' },
    { key: '7d', label: '7d' }
  ];
  const RECENT_MS = 10 * 60 * 1000;
  const DAY = 24 * 60 * 60 * 1000;
  const storageKey = (pid: string | null | undefined = projectId) =>
    `wick-loop:session-list:${compact ? 'compact' : 'full'}:${pid ?? 'all'}`;
  type SavedListState = { filter?: TimeFilter; query?: string; scrollTop?: number };
  function readSavedState(pid: string | null | undefined = projectId): SavedListState {
    try {
      const raw = JSON.parse(sessionStorage.getItem(storageKey(pid)) ?? 'null') as SavedListState | null;
      return raw && typeof raw === 'object' ? raw : {};
    } catch {
      return {};
    }
  }
  const savedFilter = (state: SavedListState): TimeFilter =>
    FILTERS.some((pill) => pill.key === state.filter) ? (state.filter as TimeFilter) : 'all';
  const savedQuery = (state: SavedListState): string =>
    typeof state.query === 'string' ? state.query : '';
  const savedPosition = (state: SavedListState): number =>
    typeof state.scrollTop === 'number' && state.scrollTop >= 0 ? state.scrollTop : 0;
  const initialSaved = readSavedState();
  let query = $state(savedQuery(initialSaved));
  let filter = $state<TimeFilter>(savedFilter(initialSaved));
  let savedScroll = $state(savedPosition(initialSaved));
  let activeKey = $state(storageKey());
  let interacted = false;
  let restored = $state(false);
  let scrollPending = $state(untrack(() => savedScroll > 0));
  let restoreToken = 0;
  let scrollToken = 0;
  let queryTimer: ReturnType<typeof setTimeout> | undefined;
  let lastEmitted = '';
  let lastQuery = untrack(() => query.trim());
  function markInteracted() {
    interacted = true;
    restored = true;
    scrollPending = false;
    restoreToken++;
  }
  function saveState(scrollTop: number) {
    if (!restored || loading) return;
    try {
      sessionStorage.setItem(storageKey(), JSON.stringify({ filter, query, scrollTop }));
    } catch {
      return;
    }
  }
  $effect(() => {
    const key = storageKey();
    if (key === activeKey) return;
    activeKey = key;
    if (interacted) return;
    const next = readSavedState();
    filter = savedFilter(next);
    query = savedQuery(next);
    savedScroll = savedPosition(next);
    scrollPending = savedScroll > 0;
    restored = false;
    lastQuery = query.trim();
    lastEmitted = '';
  });
  function fresh(updatedAt: number, key: TimeFilter): boolean {
    const now = Date.now();
    if (key === '10m') return now - updatedAt < RECENT_MS;
    if (key === 'today') {
      const midnight = new Date(now);
      midnight.setHours(0, 0, 0, 0);
      return updatedAt >= midnight.getTime();
    }
    if (key === '7d') return now - updatedAt < 7 * DAY;
    return true;
  }

  const ordered = $derived.by(() => {
    const groups: ProjectGroup[] = [];
    for (const project of projects) {
      const projSessions = sessions
        .filter((session) => session.projectId === project.id)
        .sort((a, b) => {
          const aWorking = statusOf(a.id) === 'working';
          const bWorking = statusOf(b.id) === 'working';
          if (aWorking !== bWorking) return aWorking ? -1 : 1;
          return b.updatedAt - a.updatedAt;
        });
      if (projSessions.length === 0) continue;
      const ids = new Set(projSessions.map((session) => session.id));
      const families = projSessions.filter((session) => !session.parentId || !ids.has(session.parentId)).map((parent) => {
        const children = descendants(parent.id, projSessions);
        return {
          id: parent.id,
          parent,
          children,
          working: [parent, ...children].some((session) => statusOf(session.id) === 'working'),
          updatedAt: Math.max(parent.updatedAt, ...children.map((child) => child.updatedAt))
        };
      });
      families.sort((a, b) =>
        a.working !== b.working ? (a.working ? -1 : 1) : b.updatedAt - a.updatedAt
      );
      groups.push({ project, families });
    }
    const needle = query.trim().toLowerCase();
    const kept = groups
      .map((group) => ({
        project: group.project,
        families: group.families.filter((family) => {
          if (filter === 'active' && !family.working) return false;
          if (filter !== 'all' && filter !== 'active' && !fresh(family.updatedAt, filter)) return false;
          if (!needle) return true;
          const text = [
            group.project.name,
            family.parent.title,
            family.parent.model,
            ...family.children.map((child) => `${child.title} ${child.model}`)
          ]
            .join(' ')
            .toLowerCase();
          return text.includes(needle);
        })
      }))
      .filter((group) => group.families.length > 0);
    return kept.sort((a, b) => {
      const aWorking = a.families.some((family) => family.working);
      const bWorking = b.families.some((family) => family.working);
      if (aWorking !== bWorking) return aWorking ? -1 : 1;
      if (projectId && a.project.id === projectId) return -1;
      if (projectId && b.project.id === projectId) return 1;
      return a.project.name.localeCompare(b.project.name);
    });
  });

  const shown = $derived(ordered.reduce((total, group) => total + group.families.length, 0));
  const bands = $derived.by(() => {
    const now = Date.now();
    const claimed = new Set<string>();
    const take = (key: string, label: string | null, claim: (family: Family) => boolean): Band => {
      const groups = ordered
        .map((group) => ({
          project: group.project,
          families: group.families.filter((family) => {
            if (claimed.has(family.id) || !claim(family)) return false;
            claimed.add(family.id);
            return true;
          })
        }))
        .filter((group) => group.families.length > 0);
      return {
        key,
        label,
        count: groups.reduce((total, group) => total + group.families.length, 0),
        groups
      };
    };
    return [
      take('active', 'Active', (family) => family.working),
      take('recent', 'Recent', (family) => now - family.updatedAt < RECENT_MS),
      take('current', null, (family) => !projectId || family.parent.projectId === projectId)
    ].filter((band) => band.groups.length > 0);
  });

  const titleCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const session of sessions) {
      const key = session.title.trim().toLowerCase();
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return counts;
  });
  const duplicateTitle = (session: Session) =>
    (titleCounts.get(session.title.trim().toLowerCase()) ?? 0) > 1;
  const showGoldfishBadge = (session: Session) =>
    session.reviewerRole === 'goldfish' && !/goldfish/i.test(session.title);

  const rowsOf = (family: Family, open: boolean): Row[] =>
    open
      ? [
          { session: family.parent, parent: true },
          ...family.children.map((session, index) => ({
            session,
            parent: false,
            last: index === family.children.length - 1
          }))
        ]
      : [{ session: family.parent, parent: true }];

  let editing = $state<string | null>(null);
  let draft = $state('');
  let holding = $state<string | null>(null);
  let dragging = $state<Session | null>(null);
  let trashEl: HTMLElement | undefined = $state();
  let pending = $state<Session | null>(null);

  let overTrash = $state(false);
  const menuItem = 'flex h-8 w-full cursor-pointer items-center gap-2 rounded-lg px-2 text-[13px] text-fg-2 outline-none select-none data-[highlighted]:bg-surface-hover-strong data-[highlighted]:text-fg-1';

  const COLLAPSED_KEY = 'wick-loop:collapsed-families';
  const readCollapsed = (): Set<string> => {
    try {
      const saved = JSON.parse(localStorage.getItem(COLLAPSED_KEY) ?? '[]');
      return new Set(
        Array.isArray(saved) ? saved.filter((id): id is string => typeof id === 'string') : []
      );
    } catch {
      return new Set();
    }
  };
  let collapsed = $state(readCollapsed());
  function toggleFamily(id: string) {
    const next = new Set(collapsed);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    collapsed = next;
    try {
      localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...next]));
    } catch {
    }
  }

  const HOLD_MS = 450;

  function focusAll(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
  function startRename(session: Session) {
    editing = session.id;
    draft = session.title;
  }
  function commitRename(session: Session) {
    if (editing !== session.id) return;
    editing = null;
    const title = draft.trim();
    if (title && title !== session.title) onrename(session, title);
  }
  function cancelRename() {
    editing = null;
  }

  const inside = (el: HTMLElement | undefined, event: PointerEvent) => {
    if (!el) return false;
    const box = el.getBoundingClientRect();
    return event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
  };
  function holdStart(event: PointerEvent, session: Session) {
    if (event.button !== 0 || editing === session.id) return;
    holding = session.id;
    holdToLift(event, HOLD_MS, {
      lift: () => {
        holding = null;
        dragging = session;
      },
      move: (move) => {
        overTrash = inside(trashEl, move);
      },
      drop: (up, lifted) => {
        holding = null;
        if (lifted && inside(trashEl, up)) pending = session;
        dragging = null;
        overTrash = false;
      }
    });
  }
  function onRowKey(event: KeyboardEvent, session: Session) {
    if (event.key !== 'Delete') return;
    event.preventDefault();
    pending = session;
  }
  function confirmDelete() {
    if (pending) ondelete(pending);
    pending = null;
  }

  function copyLink(session: Session) {
    void navigator.clipboard?.writeText(`${location.origin}${sessionPath(session.projectId, session.id)}`);
    toast.success('Copied');
  }
  const ago = (ms: number) => {
    const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
    if (s < 60) return 'now';
    const m = Math.round(s / 60);
    if (m < 60) return `${m}m ago`;
    const h = Math.round(m / 60);
    if (h < 24) return `${h}h ago`;
    const d = Math.round(h / 24);
    return d === 1 ? 'yesterday' : `${d}d ago`;
  };
  type VirtualRow =
    | { kind: 'band'; key: string; label: string; count: number }
    | { kind: 'project'; key: string; project: Project; labeled: boolean }
    | { kind: 'session'; key: string; row: Row; family: Family; open: boolean }
    | { kind: 'loader'; key: string };

  let viewportEl: HTMLDivElement | undefined = $state();
  let searchInput: HTMLInputElement | undefined = $state();

  const flatRows = $derived.by<VirtualRow[]>(() => {
    const out: VirtualRow[] = [];
    for (const band of bands) {
      if (band.label)
        out.push({ kind: 'band', key: `band:${band.key}`, label: band.label, count: band.count });
      for (const group of band.groups) {
        out.push({
          kind: 'project',
          key: `project:${band.key}:${group.project.id}`,
          project: group.project,
          labeled: band.label !== null
        });
        for (const family of group.families) {
          const open = !collapsed.has(family.id);
          for (const row of rowsOf(family, open)) {
            out.push({ kind: 'session', key: `session:${row.session.id}`, row, family, open });
          }
        }
      }
    }
    if (hasMore || loadingMore) out.push({ kind: 'loader', key: 'loader' });
    return out;
  });

  const estimateRow = (index: number) => {
    const item = flatRows[index];
    if (!item) return compact ? 56 : 74;
    if (item.kind === 'band') return 28;
    if (item.kind === 'project') return 24;
    if (item.kind === 'loader') return 48;
    return compact ? 56 : 74;
  };
  const itemKey = (index: number) => flatRows[index]?.key ?? index;

  const FALLBACK_RECT = { width: 320, height: 640 };
  const virtualizer = createVirtualizer({
    count: 0,
    getScrollElement: () => viewportEl ?? null,
    initialRect: FALLBACK_RECT,
    overscan: 6,
    estimateSize: estimateRow,
    getItemKey: itemKey,
    observeElementRect: (instance, cb) => {
      const el = instance.scrollElement as HTMLElement | null;
      if (!el) return;
      const measure = () => {
        const rect = el.getBoundingClientRect();
        cb({
          width: Math.round(rect.width) || FALLBACK_RECT.width,
          height: Math.round(rect.height) || FALLBACK_RECT.height
        });
      };
      measure();
      const Observer = instance.targetWindow?.ResizeObserver ?? globalThis.ResizeObserver;
      if (!Observer) return;
      const observer = new Observer(measure);
      observer.observe(el);
      return () => observer.disconnect();
    }
  });
  const virtualRows = $derived(
    $virtualizer.getVirtualItems().filter((item) => item.index >= 0 && item.index < flatRows.length)
  );
  const totalSize = $derived($virtualizer.getTotalSize());
  $effect(() => {
    get(virtualizer).setOptions({
      count: flatRows.length,
      estimateSize: estimateRow,
      getItemKey: itemKey
    });
  });

  const measureRow = (node: HTMLElement) => {
    if (!node.offsetHeight) return;
    const instance = get(virtualizer);
    instance.measureElement(node);
    return { destroy: () => instance.measureElement(null) };
  };

  function requestMore() {
    if (!hasMore || loadingMore) return;
    onloadmore?.();
  }
  let skipRowEnter = $state(true);
  let enterTimer: ReturnType<typeof setTimeout> | undefined;
  let rowNodes = new Map<unknown, HTMLElement>();
  let prevRects = new Map<unknown, DOMRect>();
  $effect.pre(() => {
    void virtualRows;
    const next = new Map<unknown, DOMRect>();
    for (const [key, node] of rowNodes) next.set(key, node.getBoundingClientRect());
    prevRects = next;
  });
  $effect(() => {
    void virtualRows;
    if (skipRowEnter) {
      prevRects = new Map();
      return;
    }
    const { duration } = flipAnimation();
    if (!duration) {
      prevRects = new Map();
      return;
    }
    for (const [key, node] of rowNodes) {
      const from = prevRects.get(key);
      if (!from) continue;
      const to = node.getBoundingClientRect();
      const dx = from.left - to.left;
      const dy = from.top - to.top;
      if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
      node.animate(
        [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'translate(0px, 0px)' }],
        { duration, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
      );
    }
    prevRects = new Map();
  });
  function trackFlip(node: HTMLElement, key: unknown) {
    rowNodes.set(key, node);
    return {
      update(next: unknown) {
        if (next === key) return;
        rowNodes.delete(key);
        key = next;
        rowNodes.set(key, node);
      },
      destroy() {
        rowNodes.delete(key);
      }
    };
  }
  onMount(() => {
    const frame = requestAnimationFrame(() => {
      if (!enterTimer) skipRowEnter = false;
    });
    return () => cancelAnimationFrame(frame);
  });
  $effect(() => {
    void activeKey;
    if (!viewportEl || restored || loading) return;
    const token = ++restoreToken;
    void tick().then(() => {
      if (token !== restoreToken || restored) return;
      const el = viewportEl;
      if (!el) return;
      restored = true;
      saveState(savedScroll);
      if (onfilterchange && (filter !== 'all' || query.trim())) emitFilter();
    });
    return () => {
      if (restoreToken === token) restoreToken++;
    };
  });
  $effect(() => {
    if (!restored || loading || !scrollPending || !viewportEl || shown <= 0) return;
    const token = ++scrollToken;
    void tick().then(() => {
      if (token !== scrollToken || !scrollPending || !viewportEl) return;
      viewportEl.scrollTop = savedScroll;
      viewportEl.dispatchEvent(new Event('scroll'));
      scrollPending = false;
      saveState(viewportEl.scrollTop);
    });
    return () => {
      if (scrollToken === token) scrollToken++;
    };
  });
  function handleScroll(event: Event) {
    skipRowEnter = true;
    clearTimeout(enterTimer);
    enterTimer = setTimeout(() => {
      enterTimer = undefined;
      skipRowEnter = false;
    }, 120);
    const el = event.currentTarget as HTMLElement;
    if (!el) return;
    saveState(el.scrollTop);
    if (el.scrollTop <= 0) return;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 180) requestMore();
  }

  function emitFilter() {
    if (!onfilterchange) return;
    const next: { q: string; sinceMs?: number; activeOnly?: boolean } = { q: query.trim() };
    if (filter === 'active') next.activeOnly = true;
    else if (filter === '10m') next.sinceMs = Date.now() - RECENT_MS;
    else if (filter === 'today') {
      const midnight = new Date();
      midnight.setHours(0, 0, 0, 0);
      next.sinceMs = midnight.getTime();
    } else if (filter === '7d') next.sinceMs = Date.now() - 7 * DAY;
    const signature = `${filter}\0${next.q}`;
    if (signature === lastEmitted) return;
    lastEmitted = signature;
    onfilterchange(next);
  }
  $effect(() => {
    void activeKey;
    void filter;
    void query;
    void restored;
    void loading;
    if (restored && !loading) saveState(viewportEl?.scrollTop ?? savedScroll);
  });
  $effect(() => {
    const trimmed = query.trim();
    if (trimmed === lastQuery) return;
    lastQuery = trimmed;
    if (!onfilterchange) return;
    clearTimeout(queryTimer);
    queryTimer = setTimeout(() => {
      queryTimer = undefined;
      emitFilter();
    }, 180);
  });
  onDestroy(() => {
    clearTimeout(queryTimer);
    clearTimeout(enterTimer);
  });
  function changeFilter(value: string | null | undefined) {
    if (!value) return;
    markInteracted();
    filter = value as TimeFilter;
    clearTimeout(queryTimer);
    queryTimer = undefined;
    if (viewportEl) viewportEl.scrollTop = 0;
    savedScroll = 0;
    scrollPending = false;
    saveState(0);
    emitFilter();
  }
  function clearFilters() {
    markInteracted();
    query = '';
    lastQuery = '';
    filter = 'all';
    clearTimeout(queryTimer);
    queryTimer = undefined;
    if (viewportEl) viewportEl.scrollTop = 0;
    savedScroll = 0;
    scrollPending = false;
    saveState(0);
    emitFilter();
  }
</script>
<nav class={cn('flex h-full min-h-0 w-full flex-col', !compact && 'mx-auto max-w-[720px]')} aria-label="Sessions">
  <div class={cn('shrink-0 pt-1 pb-2', compact ? 'bg-sidebar px-2' : 'bg-background px-3.5 pt-3 sm:px-6 sm:pt-6')}>
    <div class="relative">
      <svg viewBox="0 0 24 24" class="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 fill-none stroke-current stroke-2 text-fg-4" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
      <input
        bind:this={searchInput}
        class={cn(
          'ui-focus-ring w-full rounded-full border border-white/[0.08] bg-surface-1 pl-8 text-[13px] text-fg-1 placeholder:text-fg-4 focus:border-brand/45',
          compact ? 'h-8 max-sm:h-11' : 'h-9 max-sm:min-h-11',
          compact && onpalette ? (query ? 'pr-[4.5rem]' : 'pr-12') : query ? 'pr-9' : 'pr-3'
        )}
        placeholder="Search sessions"
        aria-label="Search sessions"
        value={query}
        oninput={(event) => {
          markInteracted();
          query = event.currentTarget.value;
        }}
      />
      {#if query}
        <button
          type="button"
          class={cn(
            'ui-focus-ring absolute top-1/2 grid size-6 max-sm:size-11 -translate-y-1/2 place-items-center rounded-full border-0 bg-transparent p-0 text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1',
            compact && onpalette ? 'right-8' : 'right-1'
          )}
          aria-label="Clear search"
          onclick={() => {
            markInteracted();
            query = '';
            searchInput?.focus();
          }}
        >
          <X class="size-3.5" />
        </button>
      {/if}
      {#if compact && onpalette}
        <button
          type="button"
          class="ui-press ui-focus-ring absolute top-1/2 right-1 grid h-6 max-sm:size-11 min-w-6 -translate-y-1/2 place-items-center rounded-md border border-border-strong/70 bg-surface-2/70 px-1 font-mono text-[10px] leading-none text-fg-3 transition-colors hover:bg-surface-3 hover:text-fg-1"
          aria-label="Command palette"
          title="Command palette (⌘K)"
          onclick={onpalette}
        >⌘K</button>
      {/if}
    </div>
    <Segmented
      label="Filter sessions"
      value={filter}
      items={FILTERS.map((pill) => ({ value: pill.key, label: pill.label }))}
      class={cn('mt-2 w-full rounded-full border-white/[0.08] bg-surface-1/80 shadow-none', compact ? 'h-7 max-sm:h-auto max-sm:min-h-11' : 'h-8 max-sm:h-auto max-sm:min-h-11')}
      indicatorClass="rounded-full border-border-strong/80 bg-surface-3 shadow-[0_1px_2px_rgb(0_0_0/0.35)] duration-[var(--dur-fast)] ease-[var(--ease-smooth)]"
      itemClass={cn(
        'h-full flex-1 shrink rounded-md px-1.5 text-[11px] data-[checked]:font-semibold data-[checked]:text-fg-1 data-[unchecked]:text-fg-4 data-[unchecked]:hover:text-fg-2 max-sm:min-h-11',
        !compact && 'min-h-6 py-1'
      )}
      onValueChange={(value) => changeFilter(value)}
    />
  </div>
  {#if dragging}
    <div
      bind:this={trashEl}
      class={cn(
        'mb-2 flex shrink-0 items-center justify-center gap-2 rounded-lg border border-dashed border-border py-3 text-[13px] text-fg-2',
        compact ? 'mx-2' : 'mx-3.5 sm:mx-6',
        overTrash && 'border-status-failed text-status-failed'
      )}
      aria-hidden="true"
    >
      <svg viewBox="0 0 24 24" class="h-4 w-4 fill-none stroke-current stroke-[1.75]"><path d="M3 6h18" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" /><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" /></svg>
      Drop to delete
    </div>
  {/if}
  <ScrollArea type="auto" class="relative min-h-0 flex-1 overflow-hidden">
    <ScrollAreaViewport
      class="h-full w-full overflow-x-hidden overflow-y-auto overscroll-contain"
      onscroll={handleScroll}
    >
      {#snippet render({ props, state, children })}
        <div {...props} bind:this={viewportEl}>{@render children?.(state)}</div>
      {/snippet}
      <ScrollAreaContent class="min-w-full">
        {#if loading}
          <div
            class={cn('grid gap-2', compact ? 'px-2 pb-2' : 'px-3.5 pb-3 sm:px-6')}
            role="status"
            aria-label="Loading sessions"
          >
            {#each [0, 1, 2, 3, 4] as _}
              <div class="flex min-h-[58px] items-center gap-3 rounded-xl border border-white/[0.08] bg-surface-card/70 px-3 py-3">
                <span class="skeleton-shimmer h-3 w-3 shrink-0 rounded-full"></span>
                <div class="grid min-w-0 flex-1 gap-1.5">
                  <span class="skeleton-shimmer h-3.5 w-40 max-w-full rounded"></span>
                  <span class="skeleton-shimmer h-3 w-24 rounded"></span>
                </div>
              </div>
            {/each}
            <span class="sr-only">Loading sessions…</span>
          </div>
        {:else}
          {#key filter}
          <div class={cn(compact ? 'px-2 pb-2' : 'px-3.5 pb-3 sm:px-6')} in:fadeAt|global={{ step: 'fast' }}>
            <div style="height: {totalSize}px; position: relative; width: 100%">
              {#each virtualRows as item (item.key)}
                {@const entry = flatRows[item.index]}
                {#if entry}
                  <div
                    class="absolute top-0 left-0 w-full"
                    style="transform: translateY({item.start}px)"
                    data-index={item.index}
                    use:measureRow
                  >
                    <div
                      class={cn(
                        'flex w-full flex-col',
                        entry.kind === 'session' && !compact && 'gap-1 pb-1.5',
                        entry.kind === 'session' && compact && 'pb-1'
                      )}
                      data-row-kind={entry.kind}
                      use:trackFlip={item.key}
                      use:flipReady
                      in:arrive|global={{ skip: skipRowEnter }}
                    >
                      {#if entry.kind === 'band'}
                        <div data-testid="section-header" class="pt-4 pb-1 font-mono text-[10px] font-medium tracking-[0.09em] text-fg-4 uppercase">{entry.label} · {entry.count}</div>
                      {:else if entry.kind === 'project'}
                        <div
                          data-testid="project-header"
                          class={entry.labeled ? 'pb-1 text-[12px] font-medium text-fg-3' : 'pt-2 pb-1 text-[12px] font-medium text-fg-3'}
                        >
                          Project · {entry.project.name}
                        </div>
                      {:else if entry.kind === 'session'}
                        {@render sessionRow(entry.row, entry.family, entry.open)}
                      {:else if entry.kind === 'loader'}
                        <div class="flex flex-wrap items-center justify-center gap-2 py-3 text-[12px] text-fg-4" data-testid="session-loader">
                          {#if loadingMore}
                            <span class="animate-pulse">Loading more sessions…</span>
                          {:else}
                            <button
                              type="button"
                              class="ui-focus-ring rounded-full border border-white/[0.08] bg-surface-1 px-3 py-1 text-[11px] font-medium text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
                              onclick={requestMore}
                            >Load more</button>
                            {#if totalCount !== null && totalCount !== undefined && totalCount > 0}
                              <span class="tabular-nums">Showing {shown} of {totalCount.toLocaleString('en-US')}</span>
                            {/if}
                          {/if}
                        </div>
                      {/if}
                    </div>
                  </div>
                {/if}
              {/each}
            </div>
            {#if shown === 0}
              <div class="py-2">
                {#if sessions.length === 0 && !query.trim() && filter === 'all'}
                  <EmptyState
                    icon={MessageSquarePlus}
                    title="No Sessions yet"
                    description="Start one with New session."
                    actionLabel={onnew ? 'New session' : ''}
                    onaction={onnew}
                  />
                {:else}
                  <EmptyState
                    icon={SearchX}
                    title="No Sessions match"
                    description="Try a different search or filter."
                    actionLabel="Clear filters"
                    onaction={clearFilters}
                  />
                {/if}
              </div>
            {/if}
          </div>
          {/key}
        {/if}
      </ScrollAreaContent>
    </ScrollAreaViewport>
    <ScrollAreaScrollbar
      orientation="vertical"
      class="pointer-events-auto absolute top-1 right-1 bottom-1 z-10 flex w-1.5 touch-none select-none rounded-full bg-white/[0.03] transition-opacity duration-[var(--dur-fast)]"
    >
      <ScrollAreaThumb class="relative flex-1 rounded-full bg-white/[0.16] transition-colors hover:bg-white/[0.28]" />
    </ScrollAreaScrollbar>
  </ScrollArea>
</nav>

<AlertDialog.Root open={pending !== null} onOpenChange={(open) => { if (!open) pending = null; }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Delete session?</AlertDialog.Title>
      <AlertDialog.Description>“{pending?.title}” will be deleted. This cannot be undone.</AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action onclick={confirmDelete}>Delete</AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
{#snippet rowMenu(session: Session)}
  <Menu>
    <MenuTrigger
      class={cn(
        'ui-focus-ring ml-1 grid shrink-0 place-items-center border-0 bg-transparent p-0 text-fg-3 opacity-0 shadow-none transition-opacity group-hover:opacity-100 hover:bg-surface-2 hover:text-fg-1 focus-visible:opacity-100 aria-expanded:bg-surface-2 aria-expanded:text-fg-1 aria-expanded:opacity-100 [@media(hover:none)]:opacity-100',
        compact ? 'size-6 max-sm:size-11' : 'size-8 max-sm:size-11'
      )}
      aria-label="Session actions"
    >
      <Ellipsis class="size-4" />
    </MenuTrigger>
    <MenuContent
      side="bottom"
      align="end"
      sideOffset={4}
      class="ui-popup z-50 flex min-w-44 flex-col rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-1 text-fg-1 shadow-popover backdrop-blur-md"
    >
      <MenuItem value="rename" label="Rename" class={menuItem} onSelect={() => startRename(session)}>
        <MenuItemIcon><Pencil class="size-3.5" /></MenuItemIcon>
        Rename
      </MenuItem>
      <MenuItem value="copy" label="Copy link" class={menuItem} onSelect={() => copyLink(session)}>
        <MenuItemIcon><Copy class="size-3.5" /></MenuItemIcon>
        Copy link
      </MenuItem>
      <MenuItem value="delete" label="Delete" destructive class={cn(menuItem, 'text-status-failed data-[highlighted]:bg-status-failed/15 data-[highlighted]:text-status-failed')} onSelect={() => (pending = session)}>
        <MenuItemIcon><Trash2 class="size-3.5" /></MenuItemIcon>
        Delete
      </MenuItem>
    </MenuContent>
  </Menu>
{/snippet}

{#snippet sessionRow(row: Row, family: Family, open: boolean)}
  {@const session = row.session}
  {@const status = statusOf(session.id)}
  {@const build = builds.get(session.id)}
  <div
    class={cn(
      'row group relative flex items-center',
      compact
        ? 'h-[52px] rounded-lg px-3'
        : 'min-h-14 rounded-xl bg-surface-1/60 border border-border/50 px-3 py-2.5 transition-[transform,background-color,border-color] duration-[var(--dur-fast)] ease-[var(--ease-spring-tactile)] active:scale-[0.98]',
        !row.parent &&
        'ml-6 before:absolute before:-left-[11px] before:w-px before:bg-border after:absolute after:top-1/2 after:-left-[11px] after:h-px after:w-3 after:bg-border',
      compact && !row.parent && (row.last ? 'before:-top-1.5 before:bottom-1/2' : 'before:-top-1.5 before:bottom-0'),
      compact &&
        row.parent &&
        open &&
        family.children.length > 0 &&
        'after:absolute after:top-[calc(50%+14px)] after:-bottom-1.5 after:left-[13px] after:w-px after:bg-border',
      !compact && !row.parent && 'ml-3 border-l border-border/60 pl-3',
      holding === session.id && 'holding',
      session.id === selectedId && 'bg-surface-3',
      dragging?.id === session.id && 'lifted'
    )}
  >
    {#if editing === session.id}
      {@render renameRow(session)}
    {:else}
      {@render sessionButton(session, status)}
      {@render rowMenu(session)}
    {/if}
    {#if row.parent && family.children.length > 0}
      {@render familyToggle(family, open)}
    {/if}
  </div>
  {#if build && pluginStore.loaded && pluginStore.isEnabled('plugin.spec')}
    <BuildLine {build} working={works(session)} href={specPath(session.projectId, session.id)} />
  {/if}
{/snippet}
{#snippet renameRow(session: Session)}
  <input
    class="min-w-0 flex-1 bg-transparent text-[14px] outline-none"
    aria-label="Session title"
    bind:value={draft}
    use:focusAll
    onkeydown={(event) => {
      if (event.key === 'Enter') commitRename(session);
      else if (event.key === 'Escape') cancelRename();
    }}
    onblur={() => commitRename(session)}
  />
{/snippet}

{#snippet sessionButton(session: Session, status: SessionStatus)}
  <button
    class="flex h-full min-w-0 flex-1 items-center gap-3 text-left max-sm:min-h-11"
    aria-current={session.id === selectedId ? 'true' : undefined}
    onpointerdown={(event) => holdStart(event, session)}
    onclick={(event) => {
      onselect(session.id);
      if (event.detail === 2) startRename(session);
    }}
    onkeydown={(event) => onRowKey(event, session)}
  >
    <span class="grid min-w-0 flex-1 gap-0.5">
      <span class="flex min-w-0 items-center gap-1.5">
        <span class="min-w-0 truncate text-[14px] font-medium tracking-[-0.01em] text-fg-1" title={session.title}>{session.title}</span>
        {#if duplicateTitle(session)}
          <span data-testid="session-duplicate-id" class="shrink-0 rounded bg-surface-2 px-1 font-mono text-[10px] text-fg-4" title={session.id}>#{session.id.slice(-4)}</span>
        {/if}
      </span>
      <span class="flex min-w-0 items-center gap-1.5 text-[12px] text-fg-3" data-testid="session-meta">
        <span class="min-w-0 truncate" data-meta="model">{modelName(session.model)}</span>
        <span class="shrink-0 text-fg-4" aria-hidden="true">·</span>
        <span class="shrink-0 tabular-nums" data-meta="time" title={new Date(session.updatedAt).toLocaleString()}>{ago(session.updatedAt)}</span>
        <span class="shrink-0 text-fg-4" aria-hidden="true">·</span>
        {@render sessionStatus(status)}
      </span>
    </span>
    {#if showGoldfishBadge(session)}
      <span class="shrink-0 rounded-md bg-surface-2 px-1.5 text-[10px] font-medium text-fg-3">Goldfish</span>
    {/if}
  </button>
{/snippet}

{#snippet sessionStatus(status: SessionStatus)}
  <span
    class={cn(
      'inline-flex shrink-0 items-center gap-1',
      status === 'working' ? 'text-status-working' : status === 'failed' ? 'text-status-failed' : 'text-fg-3'
    )}
    data-meta="status"
  >
    {#if status === 'working'}
      <span class="running-dot h-1.5 w-1.5 rounded-full bg-[var(--status-working)]" aria-label="Working"></span>
    {:else if status === 'failed'}
      <span class="h-1.5 w-1.5 rounded-full bg-[var(--status-failed)]" aria-hidden="true"></span>
    {/if}
    <span>{statusWord[status]}</span>
  </span>
{/snippet}

{#snippet familyToggle(family: Family, open: boolean)}
  <button
    type="button"
    class={cn(
      'ml-1 grid h-6 w-6 max-sm:size-11 shrink-0 place-items-center rounded-md text-fg-3 hover:text-fg-1',
      !open && family.working && 'text-status-working'
    )}
    aria-expanded={open}
    aria-label={open ? 'Collapse subagents' : 'Expand subagents'}
    onclick={() => toggleFamily(family.id)}
  >
    <svg viewBox="0 0 24 24" class={cn('h-3.5 w-3.5 fill-none stroke-current stroke-2 transition-transform', !open && '-rotate-90')} aria-hidden="true">
      <path d="m6 9 6 6 6-6" />
    </svg>
  </button>
{/snippet}


<style>
  .holding {
    background: linear-gradient(to right, rgb(255 255 255 / 0.1), rgb(255 255 255 / 0.1)) no-repeat;
    background-size: 0% 100%;
    animation: hold 450ms linear forwards;
  }
  .lifted {
    opacity: 0.6;
  }
  @keyframes hold {
    to {
      background-size: 100% 100%;
    }
  }
</style>
