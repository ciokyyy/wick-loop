<script lang="ts">
  import { onMount } from 'svelte';
  import Aperture from '@lucide/svelte/icons/aperture';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import FileText from '@lucide/svelte/icons/file-text';
  import FileType from '@lucide/svelte/icons/file-type';
  import Grid3x3 from '@lucide/svelte/icons/grid-3x3';
  import Image from '@lucide/svelte/icons/image';
  import LayoutTemplate from '@lucide/svelte/icons/layout-template';
  import Palette from '@lucide/svelte/icons/palette';
  import PenTool from '@lucide/svelte/icons/pen-tool';
  import Plug from '@lucide/svelte/icons/plug';
  import Presentation from '@lucide/svelte/icons/presentation';
  import Ruler from '@lucide/svelte/icons/ruler';
  import Shapes from '@lucide/svelte/icons/shapes';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Spline from '@lucide/svelte/icons/spline';
  import Table from '@lucide/svelte/icons/table';
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '$lib/toast';
  import { api } from '$lib/api';
  import type { CraftApp, Project } from '../api/types';
  import { fadeAt } from '$lib/motion';
  import Search from '@lucide/svelte/icons/search';
  import EmptyState from './EmptyState.svelte';
  import Switch from './ui/switch.svelte';

  let { project, onupdate, onopendesign }: {
    project: Project;
    onupdate: (project: Project) => void;
    onopendesign: () => void;
  } = $props();

  let busy = $state(false);
  let error = $state('');
  let craft = $state<CraftApp[]>([]);

  onMount(async () => {
    try {
      craft = await api.listCraft();
    } catch (problem) {
      craft = [{ name: 'figcraft', label: 'FigCraft', summary: '', url: '', web: '', installed: true }];
      error = problem instanceof Error ? problem.message : String(problem);
    }
  });

  const marks: Record<string, typeof PenTool> = {
    figcraft: PenTool,
    cadcraft: Ruler,
    craftanything: Shapes,
    deckcraft: Presentation,
    designcraft: LayoutTemplate,
    effectcraft: Sparkles,
    gridcraft: Table,
    lightcraft: Aperture,
    materialcraft: Palette,
    pdfcraft: FileText,
    photocraft: Image,
    soundcraft: AudioLines,
    texturecraft: Grid3x3,
    vectorcraft: Spline,
    wordcraft: FileType
  };
  const mark = (name: string) => marks[name] ?? Plug;

  const apps = $derived([...craft].sort((a, b) => Number(b.name === 'figcraft') - Number(a.name === 'figcraft')));
  const entry = (name: string) => project.tools.find((tool) => tool.name === name);
  let query = $state('');
  let enabledOnly = $state(false);
  const listed = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return apps.filter(
      (app) =>
        (!enabledOnly || Boolean(entry(app.name)?.enabled)) &&
        (!needle || `${app.label} ${app.name} ${app.summary}`.toLowerCase().includes(needle))
    );
  });

  async function save(tools: Project['tools']) {
    if (busy) return;
    busy = true;
    error = '';
    try {
      onupdate(await api.updateProject(project.id, { tools }));
      toast.success('Craft apps updated');
    } catch (problem) {
      error = problem instanceof Error ? problem.message : String(problem);
    } finally {
      busy = false;
    }
  }

  function toggleCraft(name: string) {
    const tool = entry(name);
    void save(
      tool
        ? project.tools.map((other) => (other.name === name ? { ...other, enabled: !other.enabled } : other))
        : [...project.tools, { name, url: '', enabled: true }]
    );
  }
</script>

<section class="grid w-full min-w-0 gap-3">
  <h2 class="text-[14px] font-semibold text-fg-1">Craft apps</h2>
  {#if project.tools.length > 0}
    <div class="flex min-w-0 items-center gap-2">
      <Input
        class="field min-w-0 flex-1 text-[13px]"
        aria-label="Search Craft apps"
        placeholder="Search Craft apps…"
        bind:value={query}
      />
      <button
        type="button"
        class={`ui-press chip inline-flex min-h-8 shrink-0 items-center px-3 text-[11px] font-medium transition-colors hover:border-border-strong hover:text-fg-1 ${enabledOnly ? 'border-border-strong bg-surface-3 text-fg-1 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)]' : ''}`}
        aria-pressed={enabledOnly}
        onclick={() => (enabledOnly = !enabledOnly)}>Enabled only</button
      >
    </div>
  {/if}
  {#key `${query}|${enabledOnly}`}
  <div class="min-w-0" in:fadeAt|global={{ step: 'fast' }}>
  <div class="min-w-0">
    <ul class="w-full min-w-0 divide-y divide-border overflow-hidden rounded-xl border border-border/80 bg-surface-1/85 shadow-card">
      {#each listed as app (app.name)}
        {@const Mark = mark(app.name)}
        <li class="flex w-full min-w-0 items-center gap-2 px-3 py-2 transition-colors hover:bg-surface-2/50">
          <span class="grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface-2 text-fg-2">
            <Mark class="size-4" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[12px] text-fg-1">{app.label}</span>
            <span class="block truncate text-[10px] text-fg-3">{app.summary}</span>
          </span>
          {#if !app.installed}
            <span class="shrink-0 rounded-full border border-border bg-surface-0/60 px-1.5 py-px text-[10px] text-fg-3">not installed</span>
          {/if}
          {#if app.name === 'figcraft'}
            <button
              type="button"
              class="ui-press -m-1 shrink-0 p-1 text-fg-3 hover:text-fg-1"
              aria-label="Open FigCraft"
              title="Open the design view"
              onclick={onopendesign}
            >
              <ArrowUpRight class="size-4" />
            </button>
          {:else if app.web || app.url}
            <a
              class="ui-press -m-1 shrink-0 p-1 text-fg-3 hover:text-fg-1"
              href={app.web || app.url}
              target="_blank"
              rel="noopener"
              aria-label={`Open ${app.label}`}
              title={app.web ? `Open the ${app.label} editor` : `Open ${app.label} on getartcraft.com`}
            >
              <ArrowUpRight class="size-4" />
            </a>
          {/if}
          <Switch
            label={`${app.label} enabled`}
            checked={entry(app.name)?.enabled ?? false}
            disabled={busy}
            onchange={() => toggleCraft(app.name)}
          />
        </li>
      {:else}
        <li class="list-none">
          <EmptyState icon={Search} title="No Craft apps match." description="Adjust the search or enabled filter to see more apps." actionLabel="Clear filters" onaction={() => { query = ''; enabledOnly = false; }} />
        </li>
      {/each}
    </ul>
  </div>
  </div>
  {/key}
  <p class="text-[11px] text-fg-4">Craft apps bring an MCP server to new Sessions.</p>
  {#if error}<p role="alert" class="text-[12px] text-status-failed">{error}</p>{/if}
</section>
