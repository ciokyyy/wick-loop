<script lang="ts">
  import { onMount } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import { toast } from '@ui-sdk/svelte/toast';
  import { api } from '$lib/api';
  import type { PromptInfo } from '$lib/api/types';

  let prompts = $state<PromptInfo[]>([]);
  let selected = $state<string | null>(null);
  let text = $state('');
  let error = $state('');
  let saving = $state(false);

  onMount(() => void load());

  async function load() {
    try {
      prompts = await api.listPrompts();
    } catch (err) {
      error = String(err);
    }
  }

  async function edit(id: string) {
    selected = id;
    error = '';
    try {
      text = (await api.getPrompt(id)).text;
    } catch (err) {
      error = String(err);
    }
  }

  async function save() {
    if (!selected) return;
    saving = true;
    error = '';
    try {
      await api.updatePrompt(selected, text);
      await load();
      toast.success('Prompt saved');
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  async function reset() {
    if (!selected) return;
    saving = true;
    error = '';
    try {
      await api.deletePrompt(selected);
      await load();
      text = (await api.getPrompt(selected)).text;
      toast.success('Prompt reset');
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }
</script>

<section class="flex flex-col gap-3">
  <div class="flex flex-col gap-1">
    <h3 class="text-[1.0625rem] font-semibold">Prompts</h3>
    <p class="text-[13px] text-fg-3">
      Edits apply to new Sessions only. A running Session keeps the text it pinned.
    </p>
  </div>
  {#if error}<p class="break-words text-[13px] text-status-failed" role="alert">{error}</p>{/if}
  <div class="grid min-w-0 gap-3 sm:grid-cols-[220px_1fr]">
    <Collapsible defaultOpen class="min-w-0 self-start rounded-2xl border border-border bg-surface-1/80 p-2 shadow-[inset_0_1px_0_rgb(255_255_255/0.035)]">
      <CollapsibleTrigger class="group flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[12px] font-medium text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1">
        <span>Prompt templates</span>
        <span class="flex items-center gap-2">
          <span class="chip">{prompts.length}</span>
          <ChevronDown class="size-4 transition-transform duration-[var(--dur-standard)] group-data-[open]:rotate-180" />
        </span>
      </CollapsibleTrigger>
      <CollapsiblePanel>
        <div class="flex min-h-0 flex-col gap-1 pt-1">
          {#each prompts as prompt (prompt.id)}
            <button
              class="flex min-w-0 items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left font-mono text-[12px] text-fg-3 transition-colors duration-[var(--dur-instant)] hover:bg-surface-2 hover:text-fg-1"
              class:bg-surface-2={selected === prompt.id}
              class:text-fg-1={selected === prompt.id}
              onclick={() => void edit(prompt.id)}
            >
              <span class="min-w-0 truncate">{prompt.id}</span>
              {#if prompt.differs}<span class="chip shrink-0">edited</span>{/if}
            </button>
          {/each}
          {#if prompts.length === 0}
            <p class="px-2 py-1.5 text-[12px] text-fg-3">No prompts available.</p>
          {/if}
        </div>
      </CollapsiblePanel>
    </Collapsible>
    <div class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border bg-surface-1/80 p-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.035)]">
      {#if selected}
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="min-w-0 break-all font-mono text-[12px] text-fg-2">{selected}</span>
          <div class="flex shrink-0 gap-2">
            <button type="button" class="btn btn-ghost ui-press" disabled={saving} onclick={() => void reset()}>Reset</button>
            <button type="button" class="btn btn-pri ui-press" disabled={saving} onclick={() => void save()}>Save</button>
          </div>
        </div>
        <Field class="flex min-w-0 flex-col gap-1.5">
          <FieldLabel class="text-[12px] font-normal text-fg-3">Prompt text</FieldLabel>
          <Textarea
            class="field min-h-[320px] w-full resize-y rounded-xl border-code-border bg-code-bg font-mono text-[12px] leading-relaxed text-fg-2 shadow-[inset_0_1px_3px_rgb(0_0_0/0.4)] focus-visible:border-border-strong"
            bind:value={text}
            spellcheck="false"
          />
          <FieldDescription class="text-[12px] text-fg-3">Saved overrides apply to new Sessions only.</FieldDescription>
        </Field>
      {:else}
        <p class="text-[13px] text-fg-3">Choose a prompt to edit it.</p>
      {/if}
    </div>
  </div>
</section>
