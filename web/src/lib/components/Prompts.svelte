<script lang="ts">
  import { onMount } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import FileText from '@lucide/svelte/icons/file-text';
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import { toast } from '$lib/toast';
  import { api } from '$lib/api';
  import type { PromptInfo } from '$lib/api/types';
  import ScrollList from './ui/scroll-list.svelte';
  import EmptyState from './EmptyState.svelte';
  let prompts = $state<PromptInfo[]>([]);
  let selected = $state<string | null>(null);
  let text = $state('');
  let error = $state('');
  let { standalone = false }: { standalone?: boolean } = $props();
  let saving = $state(false);
  let loading = $state(true);
  const selectedPrompt = $derived(prompts.find((prompt) => prompt.id === selected) ?? null);

  onMount(() => void load());

  async function load() {
    if (prompts.length === 0) loading = true;
    error = '';
    try {
      prompts = await api.listPrompts();
    } catch (err) {
      error = String(err);
    } finally {
      loading = false;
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

<section
  class="flex flex-col [--brand:var(--accent-global)] [--brand-strong:var(--accent-global-strong)] [--ring:var(--accent-global)] {standalone ? 'gap-6 p-4 sm:gap-7 sm:p-6' : 'gap-3'}"
>
  <div class="flex flex-col gap-1.5">
    <h2 class="text-[14px] font-semibold text-fg-1">Prompts</h2>
    <p class="text-[13px] text-fg-4">
      Edits apply to new Sessions only. A running Session keeps the text it pinned.
    </p>
  </div>
  {#if error}<p class="break-words text-[13px] text-status-failed" role="alert">{error}</p>{/if}
  <div class="grid min-w-0 gap-3 sm:grid-cols-[220px_1fr]">
    <Collapsible defaultOpen class="min-w-0 self-start rounded-2xl border border-border/80 bg-surface-1/85 p-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
      <CollapsibleTrigger class="group flex w-full max-sm:min-h-11 items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[13px] font-medium text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1">
        <span>Prompt templates</span>
        <span class="flex items-center gap-2">
          {#if loading}
            <span class="skeleton-shimmer h-4 w-6 rounded" aria-hidden="true"></span>
          {:else}
            <span class="chip">{prompts.length}</span>
          {/if}
          <ChevronDown class="size-4 transition-transform duration-[var(--dur-standard)] group-data-[open]:rotate-180" />
        </span>
      </CollapsibleTrigger>
      <CollapsiblePanel>
        {#if loading}
          <div class="grid min-h-[210px] content-start gap-2 pt-1" role="status" aria-label="Loading prompts">
            {#each [0, 1, 2, 3] as _}
              <span class="skeleton-shimmer h-8 w-full rounded-lg"></span>
            {/each}
            <span class="sr-only">Loading prompts…</span>
          </div>
        {:else if prompts.length === 0 && !error}
          <div class="pt-1">
            <EmptyState
              icon={FileText}
              title="No prompts available"
              description="The daemon has not registered any editable prompt templates."
              actionLabel="Reload prompts"
              onaction={() => void load()}
            />
          </div>
        {:else if prompts.length > 0}
          <div class="min-h-[210px] fade-in">
            <ScrollList label="Prompt templates" maxHeight="max-h-[210px]" class="min-h-[210px] pt-1">
              <div class="flex min-h-0 flex-col gap-1">
                {#each prompts as prompt (prompt.id)}
                  <button
                    class="flex min-w-0 max-sm:min-h-11 items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left font-mono text-[13px] text-fg-3 transition-colors duration-[var(--dur-instant)] hover:bg-surface-2 hover:text-fg-1 sm:py-1.5"
                    class:bg-surface-2={selected === prompt.id}
                    class:text-fg-1={selected === prompt.id}
                    onclick={() => void edit(prompt.id)}
                  >
                    <span class="min-w-0 truncate">{prompt.id}</span>
                    {#if prompt.differs}
                      <span class="chip shrink-0 border-[var(--accent-global)]/35 bg-[var(--accent-global-soft)] text-accent-global-fg">edited</span>
                    {/if}
                  </button>
                {/each}
              </div>
            </ScrollList>
          </div>
        {/if}
      </CollapsiblePanel>
    </Collapsible>
    <div class="flex min-w-0 flex-col gap-4 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6">
      {#if loading}
        <div class="grid gap-3" role="status" aria-label="Loading editor panel">
          <span class="skeleton-shimmer h-4 w-40 rounded"></span>
          <span class="skeleton-shimmer min-h-[320px] w-full rounded-xl"></span>
          <span class="sr-only">Loading prompt editor…</span>
        </div>
      {:else if selected}
        <div class="flex flex-col gap-4 fade-in">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="flex min-w-0 items-center gap-2">
              <span class="min-w-0 break-all font-mono text-[13px] text-fg-2">{selected}</span>
              {#if selectedPrompt?.differs}
                <span class="chip shrink-0 border-[var(--accent-global)]/35 bg-[var(--accent-global-soft)] text-accent-global-fg">edited</span>
              {/if}
            </span>
            <div class="flex shrink-0 gap-2">
              <button type="button" class="btn btn-ghost ui-press" disabled={saving} onclick={() => void reset()}>Reset</button>
              <button type="button" class="btn btn-pri ui-press" disabled={saving} onclick={() => void save()}>Save</button>
            </div>
          </div>
          <Field class="flex min-w-0 flex-col gap-1.5">
            <FieldLabel class="text-[13px] font-normal text-fg-3">Prompt text</FieldLabel>
            <Textarea
              class="field min-h-[320px] w-full resize-y rounded-xl border-code-border bg-code-bg font-mono text-[13px] leading-relaxed text-fg-2 shadow-[inset_0_1px_3px_rgb(0_0_0/0.4)] focus-visible:border-border-strong"
              bind:value={text}
              spellcheck="false"
            />
            <FieldDescription class="text-[13px] text-fg-4">Saved overrides apply to new Sessions only.</FieldDescription>
          </Field>
        </div>
      {:else if !error}
        <div class="fade-in">
          <EmptyState
            icon={FileText}
            title="Choose a prompt to edit it."
            description="Select a template on the left to view or override its text."
          />
        </div>
      {/if}
    </div>
  </div>
</section>
