<script lang="ts">
  import type { Model } from '$lib/api/types';
  import { api } from '$lib/api';
  import { chosenWindow } from '$lib/contextMeter';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { modelIconId } from '$lib/brands';
  import Composer from './Composer.svelte';
  import SessionDialog from './SessionDialog.svelte';

  let { sessionId, models, model = $bindable(''), project = null, onsubmit }: {
    sessionId: string;
    models: Model[];
    model?: string;
    project?: { id: string; name: string; root: string } | null;
    onsubmit: (text: string, files: File[], thoughtLevel: string, voice?: boolean) => Promise<void> | void;
  } = $props();
  const KICKERS = [
    { label: 'Refactor · Skill', class: 'text-accent-local-strong' },
    { label: 'Audit · Skill', class: 'text-accent-local-fg' },
    { label: 'Build · Skill', class: 'text-status-done' }
  ];
  let open = $state(false);
  let tab = $state<'model' | 'context'>('model');
  let effort = $state('');
  let seed = $state<string | null>(null);
  let starters = $state<{ label: string; text: string; description: string; kicker: { label: string; class: string } }[]>([]);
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
      starters = list.slice(0, 3).map((skill, index) => ({
        label: skill.name,
        text: `/${skill.name} `,
        description: skill.description,
        kicker: KICKERS[index % KICKERS.length]
      }));
    }).catch(() => {});
    return () => { live = false; };
  });
</script>

<div class="relative flex flex-1 flex-col items-center justify-center overflow-hidden px-4 pb-6 pt-6 sm:px-10 sm:pt-10">
  <div class="pointer-events-none absolute top-[-140px] h-[340px] w-[620px] max-w-[95vw] rounded-full bg-brand/[0.09] blur-[110px]" aria-hidden="true"></div>
  <div class="relative flex w-full max-w-[780px] flex-col items-center gap-5 text-center sm:gap-7">
    {#if project}
      <span class="inline-flex max-w-full min-w-0 items-center gap-2 rounded-full border border-brand/30 bg-brand/10 px-3.5 py-1 font-mono text-[11px] text-accent-local-fg">
        <span class="size-1.5 shrink-0 rounded-full bg-brand shadow-[0_0_10px_rgba(235,83,36,0.9)]" aria-hidden="true"></span>
        <span class="truncate">{project.name}</span>
        <span class="hidden h-3 w-px bg-brand/30 sm:block" aria-hidden="true"></span>
        <span class="hidden max-w-[300px] truncate text-accent-local-fg/75 sm:inline">{project.root}</span>
      </span>
    {/if}
    <div class="flex flex-col items-center gap-2.5">
      <h1 class="font-display text-[32px] leading-[1.08] font-bold tracking-[-0.035em] text-fg-1 sm:text-[42px] lg:text-[44px]">
        What are we building <em class="font-serif font-normal italic text-accent-local-fg">tonight?</em>
      </h1>
      <p class="max-w-[540px] text-[14.5px] leading-relaxed text-fg-4">
        Launch an agent with repository rules, MCP tools, and project secrets pre-attached.
      </p>
    </div>
    <div class="relative w-full">
      <Composer
        {sessionId}
        model={selected?.label ?? model}
        modelId={model}
        {models}
        contextSize={size}
        {effort}
        starters={[]}
        bind:seed
        providerIcon={selected ? modelIconId(selected) : ''}
        imageInput={selected?.image_input ?? false}
        onselectmodel={(pick) => { model = pick.model; effort = pick.thoughtLevel; }}
        ondetails={(next) => { tab = next; open = true; }}
        onsubmit={(text, files, voice) => (voice ? onsubmit(text, files, effort, true) : onsubmit(text, files, effort))}
        oncancel={() => {}}
      />
    </div>
    {#if starters.length > 0}
      <div class="grid w-full grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3" aria-label="Starter prompts">
        {#each starters as starter (starter.label)}
          <button
            type="button"
            aria-label={starter.label}
            class="group flex min-h-[112px] flex-col items-start gap-1 rounded-2xl border border-white/[0.08] bg-surface-card p-4 text-left shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] transition-[transform,border-color,box-shadow] duration-[var(--dur-fast)] hover:-translate-y-0.5 hover:border-brand/35 hover:shadow-[inset_0_1px_0_rgba(255,255,255,0.08),0_14px_34px_-18px_rgba(235,83,36,0.45)]"
            onclick={() => { seed = starter.text; }}
          >
            <span class="font-mono text-[10px] tracking-[0.08em] uppercase {starter.kicker.class}">{starter.kicker.label}</span>
            <span class="mt-1 font-display text-[13.5px] font-semibold text-fg-1">/{starter.label}</span>
            <span class="line-clamp-2 text-[12px] text-fg-soft">{starter.description}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>
<SessionDialog bind:open bind:tab {models} {model} thoughtLevel={effort}
  used={null} {size} breakdown={null}
  onapply={(pick) => { model = pick.model; effort = pick.thoughtLevel; }} oncache={() => {}} />
