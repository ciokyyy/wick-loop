<script lang="ts">
  import { api } from '$lib/api';
  import type { SkillSummary } from '$lib/api/types';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import Icon from './Icon.svelte';

  let { projectId = null, onopen = () => {} }: {
    projectId?: string | null;
    onopen?: (name: string) => void;
  } = $props();

  let skills = $state<SkillSummary[]>([]);
  let error = $state('');

  let query = $state('');
  let origin = $state('all');
  const origins = $derived([...new Set(skills.map((skill) => skill.origin))].sort());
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
      return;
    }
    void (async () => {
      try {
        skills = await api.listSkills(projectId);
      } catch (cause) {
        error = String(cause);
      }
    })();
  });
</script>

<section class="flex min-h-0 flex-1 flex-col gap-2 overflow-auto bg-surface-0 p-4">
  {#if error}
    <p class="text-[13px] text-red-400">{error}</p>
  {/if}

  {#if skills.length > 0}
    <div class="grid gap-2">
      <input
        class="field text-[13px]"
        aria-label="Search skills"
        placeholder="Search skills…"
        bind:value={query}
      />
      <div class="flex flex-wrap items-center gap-1">
        {#each ['all', ...origins] as key (key)}
          <button
            type="button"
            class={`chip inline-flex min-h-7 shrink-0 items-center px-2.5 text-[11px] font-medium transition-colors hover:border-border-strong hover:text-fg-1 ${origin === key ? 'border-border-strong bg-surface-3 text-fg-1' : ''}`}
            aria-pressed={origin === key}
            onclick={() => (origin = key)}
          >
            {key === 'all' ? `All (${skills.length})` : key}
          </button>
        {/each}
      </div>
    </div>
  {/if}

  {#each [{ label: 'This project', list: scope }, { label: 'Global', list: shared }] as group (group.label)}
    <div class="grid gap-0.5">
      <p class="px-2 pt-1.5 pb-1 text-[11px] font-medium text-fg-3">
        {group.label} ({group.list.length})
      </p>
      {#each group.list as skill (skill.path)}
        <button class="row flex h-[60px] items-center gap-3 px-3 py-2.5 text-left" onclick={() => onopen(skill.name)}>
          <span class="grid min-w-0 flex-1 gap-0.5">
            <span class="truncate text-[13px] font-semibold text-fg-1">{skill.name}</span>
            <span class="truncate text-[12px] text-fg-3">{skill.description}</span>
          </span>
          <span class="shrink-0 rounded-full border border-border px-2 py-0.5 text-[11px] text-fg-3">{skill.origin}</span>
          <Icon name="chevron-right" class="size-4 shrink-0 text-fg-4" />
        </button>
      {:else}
        <p class="px-3 py-2 text-[13px] text-fg-3">
          {query || origin !== 'all' ? 'No skills match these filters.' : 'No skills here.'}
        </p>
      {/each}
    </div>
  {/each}
</section>
