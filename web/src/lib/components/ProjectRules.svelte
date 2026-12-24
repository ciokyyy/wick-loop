<script lang="ts">
  import { api } from '$lib/api';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import { toast } from '$lib/toast';
  import Button from './ui/button.svelte';
  import type { Project } from '$lib/api/types';

  let { project }: { project: Project } = $props();

  const MAX = 8192;
  const SCOPES = [
    { id: 'project', label: 'This project' },
    { id: 'global', label: 'Global' }
  ] as const;
  type Scope = (typeof SCOPES)[number]['id'];
  let text = $state('');
  let scope = $state<Scope>('project');
  let draft = $state('');
  let saving = $state(false);
  let error = $state('');
  let loading = $state(true);

  const bytes = $derived(new TextEncoder().encode(draft).length);
  const dirty = $derived(draft !== text);
  const tooLong = $derived(bytes > MAX);
  const lines = $derived(draft.split('\n').length);
  const numbers = $derived(Array.from({ length: lines }, (_, index) => index + 1).join('\n'));
  const pct = $derived(Math.min(100, Math.round((bytes / MAX) * 100)));

  $effect(() => {
    const current = scope;
    let cancelled = false;
    error = '';
    text = '';
    draft = '';
    loading = true;
    void (async () => {
      try {
        const rules =
          current === 'global' ? await api.getRules() : await api.getProjectRules(project.id);
        if (cancelled) return;
        text = rules.text;
        draft = rules.text;
      } catch (cause) {
        if (cancelled) return;
        error = cause instanceof Error ? cause.message : String(cause);
      } finally {
        if (!cancelled) loading = false;
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  async function save() {
    saving = true;
    error = '';
    try {
      if (scope === 'global') await api.putRules(draft);
      else await api.putProjectRules(project.id, draft);
      text = draft;
      toast.success('Rules saved');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      saving = false;
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-auto p-4 sm:p-6">
  <section class="grid w-full max-w-[920px] min-w-0 gap-3">
    <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
      <h2 class="text-[14px] font-semibold text-fg-1">Project Rules &amp; Instructions</h2>
      <span class="min-w-0 flex-1"></span>
      <span class="min-w-0 max-w-full truncate font-mono text-[11px] text-fg-4">
        {scope === 'global' ? 'Every project' : `${project.root}/RULES.md`}
      </span>
    </div>
    <div
      aria-label="Rules scope"
      class="flex w-fit gap-1 rounded-xl border border-border/80 bg-surface-1/80 p-1 shadow-card"
      role="group">
      {#each SCOPES as item}
        <button
          aria-pressed={scope === item.id}
          class="btn ui-press {scope === item.id ? 'btn-pri' : ''}"
          onclick={() => (scope = item.id)}
          type="button">{item.label}</button>
      {/each}
    </div>
    <Field class="flex min-w-0 flex-col overflow-hidden rounded-xl border border-code-border bg-code-bg shadow-[inset_0_1px_3px_rgb(0_0_0/0.35)] focus-within:border-fg-3">
      <div class="flex flex-col gap-0.5 border-b border-border/70 bg-surface-1/60 px-3 py-2">
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <FieldLabel class="text-[12px] font-medium text-fg-2">
            {scope === 'global' ? 'Global rules' : 'Project rules'}
          </FieldLabel>
          <span class="min-w-0 flex-1"></span>
          {#if !loading && !dirty && !saving && !error && text.length > 0}
            <span class="text-[11px] text-fg-4">Saved</span>
          {/if}
          <span class="text-[11px] text-fg-4">RULES.md</span>
        </div>
        <FieldDescription class="text-[11px] text-fg-4">
          Sent to the model with every turn, after the system prompt. Edits apply on the next turn.
        </FieldDescription>
      </div>
      {#if loading}
        <div class="grid min-h-[384px] content-start gap-2.5 px-3 py-3" role="status" aria-label="Loading rules">
          <span class="skeleton-shimmer h-3.5 w-2/6 rounded"></span>
          <span class="skeleton-shimmer h-3.5 w-4/5 rounded"></span>
          <span class="skeleton-shimmer h-3.5 w-3/5 rounded"></span>
          <span class="skeleton-shimmer h-3.5 w-1/2 rounded"></span>
          <span class="sr-only">Loading rules…</span>
        </div>
      {:else}
        <div class="flex min-w-0 overflow-hidden">
          <pre
            aria-hidden="true"
            class="shrink-0 select-none border-r border-border/60 bg-surface-1/40 py-3 pr-2 pl-3 text-right font-mono text-[12px] leading-5 text-fg-4">{numbers}</pre>
          <Textarea
            aria-label={scope === 'global' ? 'Global rules' : 'Project rules'}
            class="min-w-0 flex-1 resize-none border-0 bg-transparent py-3 pr-3 font-mono text-[12px] leading-5 text-fg-1 shadow-none outline-none focus:outline-none"
            rows={Math.max(lines, 18)}
            wrap="off"
            placeholder="Write rules for this project…"
            spellcheck="false"
            bind:value={draft}
          />
        </div>
      {/if}
    </Field>
    <div class="flex flex-wrap items-center gap-2">
      <span class={tooLong ? 'text-[11px] text-status-failed' : 'text-[11px] text-fg-3'}>
        {bytes.toLocaleString('en-US')} / {MAX.toLocaleString('en-US')} bytes
      </span>
      <div class="h-1 w-28 overflow-hidden rounded-full bg-surface-2" aria-hidden="true">
        <div
          class={tooLong ? 'h-full rounded-full bg-status-failed' : 'h-full rounded-full bg-[var(--accent-local)]'}
          style:width={`${pct}%`}
        ></div>
      </div>
      <span class="flex-1"></span>
      <Button disabled={!dirty || saving} onclick={() => (draft = text)}>Revert</Button>
      <Button variant="primary" disabled={!dirty || saving || tooLong} onclick={save}>Save rules</Button>
    </div>
    <p class="text-[11px] text-fg-4">Global rules load first, project rules last. Over 8 KiB is cut with a marker.</p>
    {#if error}
      <p class="text-[12px] text-status-failed" role="alert">{error}</p>
    {/if}
  </section>
</div>
