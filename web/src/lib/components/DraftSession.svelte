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

<div class="relative flex flex-1 items-center justify-center overflow-hidden px-4 pb-4 pt-8 sm:pt-12">
  <div class="pointer-events-none absolute top-1/2 left-1/2 h-[320px] w-[620px] max-w-[95vw] -translate-x-1/2 -translate-y-1/2 rounded-full bg-[radial-gradient(ellipse_at_center,rgba(255,122,61,0.16),transparent_68%)] blur-2xl" aria-hidden="true"></div>
  <div class="relative flex w-full max-w-[780px] flex-col items-center gap-4 text-center sm:gap-5">
    {#if project}
      <span class="inline-flex min-w-0 max-w-full items-center gap-2 rounded-full border border-white/[0.12] bg-[#131620]/90 px-3 py-1.5 text-[12px] text-fg-2 shadow-[inset_0_1px_0_rgb(255_255_255/0.06),0_1px_2px_rgb(0_0_0/0.25)] backdrop-blur-md">
        <FolderClosed class="size-3.5 shrink-0 text-[#FFB37A]" />
        <span class="truncate font-medium">{project.name}</span>
        <span class="hidden h-3 w-px bg-white/[0.14] sm:block"></span>
        <span class="hidden max-w-[300px] truncate font-mono text-[11px] text-[#7A819A] sm:inline">{project.root}</span>
      </span>
    {/if}
    <div class="flex flex-col items-center gap-2">
      <h1 class="font-display text-[32px] leading-[1.05] font-bold tracking-[-0.03em] text-fg-1 sm:text-[44px]">What are we working on <span class="text-[#FF9461] italic">today?</span></h1>
      <p class="max-w-md text-[13px] leading-relaxed text-fg-3">Describe the outcome. The Session starts in this Project's folder.</p>
    </div>
  </div>
</div>
<Composer {sessionId} model={selected?.label ?? model} contextSize={size} effort={effort} starters={starters}
  providerIcon={selected ? modelIconId(selected) : ''} imageInput={selected?.image_input ?? false}
  ondetails={(next) => { tab = next; open = true; }}
  onsubmit={(text, files) => onsubmit(text, files, effort)} oncancel={() => {}} />
<SessionDialog bind:open bind:tab {models} {model} thoughtLevel={effort}
  used={null} {size} breakdown={null}
  onapply={(pick) => { model = pick.model; effort = pick.thoughtLevel; }} oncache={() => {}} />
