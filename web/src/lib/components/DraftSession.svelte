<script lang="ts">
  import type { Model } from '$lib/api/types';
  import { api } from '$lib/api';
  import { chosenWindow } from '$lib/contextMeter';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { modelIconId } from '$lib/brands';
  import FolderClosed from '@lucide/svelte/icons/folder-closed';
  import Composer from './Composer.svelte';
  import SessionDialog from './SessionDialog.svelte';

  let { sessionId, models, model = $bindable(''), project = null, onsubmit }: {
    sessionId: string;
    models: Model[];
    model?: string;
    project?: { id: string; name: string; root: string } | null;
    onsubmit: (text: string, files: File[], thoughtLevel: string) => Promise<void> | void;
  } = $props();
  let open = $state(false);
  let tab = $state<'model' | 'context'>('model');
  let effort = $state('');
  let starters = $state<{ label: string; text: string }[]>([]);
  const selected = $derived(models.find((entry) => entry.id === model));
  const size = $derived(chosenWindow(selected?.context_window, 0));
  $effect(() => {
    if (!selected?.efforts.includes(effort)) effort = selected?.efforts[0] ?? '';
  });
  $effect(() => {
    const id = project?.id;
    if (!id || !pluginStore.loaded || !pluginStore.isEnabled('plugin.skills')) {
      starters = [];
      return;
    }
    let live = true;
    void api.listSkills(id).then((list) => {
      if (!live) return;
      starters = list.slice(0, 4).map((skill) => ({ label: skill.name, text: `/${skill.name} ` }));
    }).catch(() => {});
    return () => { live = false; };
  });
</script>

<div class="flex flex-1 flex-col items-center justify-center gap-4 px-4 pb-6 pt-10 text-center">
  {#if project}
    <span class="inline-flex min-w-0 max-w-full items-center gap-2 rounded-full border border-border bg-surface-1 px-3 py-1 text-[12px] text-fg-2">
      <FolderClosed class="size-3.5 shrink-0 text-fg-4" />
      <span class="truncate font-medium">{project.name}</span>
      <span class="hidden max-w-[260px] truncate font-mono text-[11px] text-fg-4 sm:inline">{project.root}</span>
    </span>
  {/if}
  <div class="flex flex-col items-center gap-1.5">
    <h1 class="text-2xl font-semibold tracking-[-0.01em]">What are we working on today?</h1>
    <p class="max-w-md text-[13px] text-fg-3">Describe the outcome. The Session starts in this Project's folder.</p>
  </div>
</div>
<Composer {sessionId} model={selected?.label ?? model} contextSize={size} effort={effort} starters={starters}
  providerIcon={selected ? modelIconId(selected) : ''} imageInput={selected?.image_input ?? false}
  ondetails={(next) => { tab = next; open = true; }}
  onsubmit={(text, files) => onsubmit(text, files, effort)} oncancel={() => {}} />
<SessionDialog bind:open bind:tab {models} {model} thoughtLevel={effort}
  used={null} {size} breakdown={null}
  onapply={(pick) => { model = pick.model; effort = pick.thoughtLevel; }} oncache={() => {}} />
