<script lang="ts">
  import { api } from '$lib/api';
  import type { SkillSummary } from '$lib/api/types';
  import { Input } from '@ui-sdk/svelte/input';
  import { SegmentedControl, SegmentedControlIndicator, SegmentedControlItem } from '@ui-sdk/svelte/segmented-control';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import SearchX from '@lucide/svelte/icons/search-x';
  import { fadeAt } from '$lib/motion';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import Icon from './Icon.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import EmptyState from './EmptyState.svelte';
  let { projectId = null, onopen = () => {} }: {
    projectId?: string | null;
    onopen?: (name: string) => void;
  } = $props();

  let skills = $state<SkillSummary[]>([]);
  let error = $state('');
  let loading = $state(true);

  let query = $state('');
  let origin = $state('all');
  const CANONICAL_ORIGINS = ['agent', 'downloaded', 'human'];
  const origins = $derived([...new Set([...CANONICAL_ORIGINS, ...skills.map((skill) => skill.origin)])]);
  const hits = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return skills.filter(
      (skill) =>
        (origin === 'all' || skill.origin === origin) &&
        (!needle || `${skill.name} ${skill.description} ${skill.origin}`.toLowerCase().includes(needle))
    );
  });
  const scope = $derived(hits.filter((skill) => skill.project));
  const shared = $derived(hits.filter((skill) => !skill.project));

  $effect(() => {
    if (!pluginStore.isEnabled('plugin.skills')) {
      skills = [];
      error = '';
      loading = false;
      return;
    }
    error = '';
    loading = true;
    let cancelled = false;
    void (async () => {
      try {
        const next = await api.listSkills(projectId);
        if (!cancelled) skills = next;
      } catch (cause) {
        if (!cancelled) error = String(cause);
      } finally {
        if (!cancelled) loading = false;
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  function clearFilters() {
    query = '';
    origin = 'all';
  }
</script>
<section class="flex min-h-0 w-full flex-1 flex-col gap-3 overflow-auto bg-surface-0 p-4">
  {#if error}
    <p class="text-[13px] text-status-failed" role="alert">{error}</p>
  {/if}

  {#if loading}
    <div class="grid gap-3" role="status" aria-label="Loading skills">
      <div class="grid gap-2">
        <span class="skeleton-shimmer h-9 w-full rounded-xl"></span>
        <span class="skeleton-shimmer h-8 w-56 rounded-xl"></span>
      </div>
      {#each ['This project', 'Global'] as label (label)}
        <div class="grid gap-1.5">
          <span class="skeleton-shimmer ml-1 h-3 w-24 rounded"></span>
          <div class="overflow-hidden rounded-xl border border-border/80 bg-surface-1/85">
            {#each [0, 1, 2] as _}
              <div class="flex min-h-[60px] items-center gap-3 border-b border-border/70 px-3 py-2.5 last:border-b-0">
                <span class="grid min-w-0 flex-1 gap-1.5">
                  <span class="skeleton-shimmer h-3.5 w-32 rounded"></span>
                  <span class="skeleton-shimmer h-3 w-56 max-w-full rounded"></span>
                </span>
                <span class="skeleton-shimmer h-5 w-16 rounded-full"></span>
              </div>
            {/each}
          </div>
        </div>
      {/each}
      <span class="sr-only">Loading skills…</span>
    </div>
  {:else if !(error && skills.length === 0)}
    {#if skills.length > 0}
      <div class="grid gap-2">
        <Input
          class="field text-[13px]"
          aria-label="Search skills"
          placeholder="Search skills…"
          bind:value={query}
        />
        <SegmentedControl
          aria-label="Filter skills by origin"
          value={origin}
          onValueChange={(next) => {
            if (next) origin = next;
          }}
          class="flex w-fit max-w-full flex-wrap items-center gap-0.5 rounded-xl border border-border/70 bg-surface-1/80 p-0.5 shadow-card"
        >
          <SegmentedControlIndicator
            class="rounded-lg border border-border-strong/70 bg-surface-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)] transition-[left,width,top,height] duration-[var(--dur-base)] ease-[var(--ease-in-out-quint)]"
          />
          {#each ['all', ...origins] as key (key)}
            <SegmentedControlItem
              value={key}
              class="flex h-7 shrink-0 items-center justify-center whitespace-nowrap rounded-lg px-2.5 text-[11px] font-medium transition-colors data-[checked]:text-fg-1 data-[unchecked]:text-fg-3 data-[unchecked]:hover:text-fg-1"
            >
              {key === 'all' ? `All (${skills.length})` : key}
            </SegmentedControlItem>
          {/each}
        </SegmentedControl>
      </div>
    {/if}

    {#if hits.length === 0}
      <EmptyState
        icon={skills.length > 0 ? SearchX : Sparkles}
        title={skills.length > 0 && (query || origin !== 'all') ? 'No skills match' : 'No skills here'}
        description={skills.length > 0 && (query || origin !== 'all')
          ? 'Try a different search or origin.'
          : 'No skills are installed for this project or globally.'}
        actionLabel={skills.length > 0 && (query || origin !== 'all') ? 'Clear filters' : ''}
        onaction={skills.length > 0 && (query || origin !== 'all') ? clearFilters : undefined}
      />
    {:else}
      {#key `${origin}|${query}`}
      <div class="grid gap-3" in:fadeAt|global={{ step: 'fast' }}>
        {#each [{ label: 'This project', list: scope }, { label: 'Global', list: shared }] as group (group.label)}
          <div class="grid gap-1.5">
            <p class="px-1 pt-1 text-[11px] font-medium text-fg-3">
              {group.label} ({group.list.length})
            </p>
            <ScrollList
              label={group.label}
              maxHeight="max-h-[320px]"
              class="rounded-xl border border-border/80 bg-surface-1/85 shadow-card"
            >
              {#each group.list as skill (skill.path)}
                <button
                  class="ui-press flex min-h-[60px] w-full min-w-0 items-center gap-3 border-b border-border/70 px-3 py-2.5 text-left transition-colors last:border-b-0 hover:bg-surface-2/60"
                  onclick={() => onopen(skill.name)}
                >
                  <span class="grid min-w-0 flex-1 gap-0.5">
                    <span class="truncate text-[13px] font-semibold text-fg-1">{skill.name}</span>
                    <span class="truncate text-[12px] text-fg-3">{skill.description}</span>
                  </span>
                  <span class="shrink-0 rounded-full border border-border px-2 py-0.5 text-[11px] text-fg-3">
                    {skill.origin}
                  </span>
                  <Icon name="chevron-right" class="size-4 shrink-0 text-fg-4" />
                </button>
              {/each}
            </ScrollList>
          </div>
        {/each}
      </div>
      {/key}
    {/if}
  {/if}
</section>
