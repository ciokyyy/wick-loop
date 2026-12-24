<script lang="ts">
  import type { Project, Session, SessionStatus } from '$lib/api/types';
  import { Command, CommandInput, CommandItem, CommandList } from '@ui-sdk/svelte/command';
  import { Root as PopoverRoot, Content as PopoverContent, Trigger as PopoverTrigger } from '$lib/components/ui/popover';
  import PlusIcon from '@lucide/svelte/icons/plus';
  import Check from '@lucide/svelte/icons/check';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import { cn } from '$lib/utils';

  let {
    projects,
    projectId = null,
    sessions = [],
    statuses = {},
    class: className,
    onselectproject,
    onnewproject
  }: {
    projects: Project[];
    projectId?: string | null;
    sessions?: Session[];
    statuses?: Record<string, SessionStatus>;
    class?: string;
    onselectproject: (id: string) => void;
    onnewproject: () => void;
  } = $props();

  const ADD = '__new__';
  const projectOf = (id: string | null) => projects.find((project) => project.id === id);
  const hue = (id: string) => [...id].reduce((sum, char) => (sum * 31 + char.charCodeAt(0)) % 360, 7);
  const tint = (id: string) => `background: hsl(${hue(id)} 45% 50% / 0.22); color: hsl(${hue(id)} 70% 72%)`;
  const liveCount = (id: string) =>
    sessions.filter((session) => session.projectId === id && statuses[session.id] === 'working').length;
  const ordered = $derived([...projects].sort((a, b) => Number(b.id === projectId) - Number(a.id === projectId)));
  let open = $state(false);
  let search = $state('');
  let highlight = $state<string | null>(null);


  function pick(value: string) {
    if (!value) return;
    open = false;
    search = '';
    if (value === ADD) onnewproject();
    else if (value !== projectId) onselectproject(value);
  }
  function toBody(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }
</script>

{#snippet mark(project: Project, size: string)}
  <span class={cn('grid shrink-0 place-items-center rounded-lg border border-white/10 font-semibold uppercase shadow-[inset_0_1px_0_rgb(255_255_255/0.12)]', size)} style={tint(project.id)} aria-hidden="true">{project.name.charAt(0)}</span>
{/snippet}

<PopoverRoot bind:open onOpenChange={(next) => { if (!next) { search = ''; highlight = null; } }}>
  <PopoverTrigger
    role="combobox"
    aria-expanded={open}
    aria-label="Project"
    class={cn('ui-press flex h-9 max-sm:min-h-11 min-w-0 items-center gap-2 rounded-xl border border-white/[0.08] bg-surface-input px-2 text-left shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] transition-colors hover:border-white/[0.14] hover:bg-surface-raised', className)}
  >
    {@const current = projectOf(projectId)}
    {#if current}{@render mark(current, 'size-6 text-[11px] max-sm:hidden')}{/if}
    <span class="min-w-0 flex-1 truncate text-[13.5px] font-semibold tracking-[-0.01em] text-fg-1">{current?.name ?? 'Select a Project'}</span>
    <ChevronsUpDown class="size-3.5 shrink-0 text-fg-4" />
  </PopoverTrigger>
  {#if open}
    <button type="button" aria-label="Close project picker" class="fixed inset-0 z-40 border-0 bg-black/55 p-0" use:toBody onclick={() => (open = false)}></button>
  {/if}
  <PopoverContent side="bottom" align="start" sideOffset={6}
    class="w-[min(320px,calc(100vw-1.5rem))] gap-0 overflow-hidden rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-0 text-fg-1 shadow-[0_24px_60px_-20px_rgba(0,0,0,0.8)] backdrop-blur-xl">
    <Command bind:value={highlight} bind:query={search} autoHighlight onAction={(value) => pick(String(value))}>
      <div class="flex h-10 shrink-0 items-center gap-2 border-b border-white/[0.07] px-3">
        <span class="shrink-0 rounded-md border border-white/10 bg-white/[0.04] px-1.5 py-0.5 font-mono text-[9.5px] text-fg-4">⌘P</span>
        <CommandInput aria-label="Search projects" placeholder="Search projects…" class="h-9 w-full min-w-0 flex-1 border-0 bg-transparent px-0 text-[12.5px] text-fg-1 placeholder:text-fg-4 focus:outline-none" />
      </div>
      <div class="flex items-center justify-between px-3 pt-2.5 pb-1">
        <span class="text-[10px] font-semibold tracking-[0.1em] text-fg-4 uppercase">Workspaces ({projects.length})</span>
      </div>
      <CommandList class="max-h-[min(52dvh,340px)] overflow-y-auto p-1.5 pb-3">
        {#each ordered as project (project.id)}
          {@const live = liveCount(project.id)}
          <CommandItem
            value={project.id}
            label={`${project.name} ${project.root}`}
            keywords={[project.name, project.root]}
            class={cn(
              'group relative flex max-sm:min-h-11 w-full cursor-pointer items-center gap-2.5 rounded-xl px-2 py-2 text-left transition-colors data-[highlighted]:bg-surface-badge',
              project.id === projectId && 'bg-surface-badge'
            )}
          >
            {@render mark(project, 'size-7 text-[12px]')}
            <span class="min-w-0 flex-1">
              <span class="block truncate text-[12.5px] font-medium text-fg-1">{project.name}</span>
              <span class="block truncate font-mono text-[10.5px] text-fg-4">{project.root}</span>
            </span>
            {#if live > 0}
              <span class="shrink-0 rounded-full border border-brand/25 bg-brand/12 px-1.5 py-0.5 font-mono text-[9.5px] text-accent-local-fg">{live} live</span>
            {/if}
            {#if project.id === projectId}
              <Check class="size-3.5 shrink-0 text-accent-local-fg" />
              <span class="absolute top-2 bottom-2 left-0 w-[2px] rounded-r-full bg-brand" aria-hidden="true"></span>
            {/if}
          </CommandItem>
        {/each}
        <div class="my-1 h-px bg-white/[0.07]"></div>
        <CommandItem
          value={ADD}
          label="Add project"
          keywords={['add', 'new', 'folder']}
          class="flex max-sm:min-h-11 w-full cursor-pointer items-center gap-2.5 rounded-xl px-2 py-2 text-left text-[12.5px] text-accent-local-fg transition-colors data-[highlighted]:bg-surface-badge"
        >
          <span class="grid size-7 shrink-0 place-items-center rounded-lg border border-dashed border-brand/40 text-accent-local-fg"><PlusIcon class="size-3.5" /></span>
          <span class="font-medium">Add project folder</span>
        </CommandItem>
      </CommandList>
    </Command>
  </PopoverContent>
</PopoverRoot>
