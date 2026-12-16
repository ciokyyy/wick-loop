<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '$lib/api';
  import { call } from '$lib/api/client';
  import { fadeAt } from '$lib/motion';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as AlertDialog from './ui/alert-dialog';
  import FolderPicker from './FolderPicker.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import Select from './Select.svelte';
  import type { Model, Project } from '$lib/api/types';

  let { project, onupdate = () => {}, ondelete = async () => {}, sessionCount = 0 }: {
    project: Project;
    onupdate?: (project: Project) => void;
    ondelete?: (project: Project) => Promise<void>;
    sessionCount?: number;
  } = $props();

  let name = $state(untrack(() => project.name));
  let root = $state(untrack(() => project.root));
  let model = $state(untrack(() => project.defaultModel ?? ''));
  let effort = $state(untrack(() => project.defaultReasoningEffort ?? ''));
  let savedModel = $state(untrack(() => project.defaultModel ?? ''));
  let savedEffort = $state(untrack(() => project.defaultReasoningEffort ?? ''));
  let models = $state<Model[]>([]);
  let saving = $state(false);
  let savingModel = $state(false);
  let rootError = $state('');
  let modelError = $state('');
  let confirmOpen = $state(false);
  let typed = $state('');
  let pickerOpen = $state(false);
  let deleting = $state(false);
  let deleteError = $state('');

  const dirty = $derived(name !== project.name || root !== project.root);
  const modelDirty = $derived(model !== savedModel || effort !== savedEffort);
  const overridden = $derived(model !== '' || effort !== '');
  const effortOptions = $derived.by(() => {
    const selected = models.find((entry) => entry.id === model);
    const values = [...new Set([...(selected?.efforts ?? []), ...(effort ? [effort] : [])])];
    return values.map((value) => ({ value, label: value }));
  });

  onMount(async () => {
    try {
      if (typeof api.listModels === 'function') models = await api.listModels();
    } catch {
      // The picker still shows the saved model id when the catalog is unavailable.
    }
  });

  function chooseModel(id: string) {
    model = id;
    const allowed = models.find((entry) => entry.id === id)?.efforts ?? [];
    if (effort && !allowed.includes(effort)) effort = '';
  }

  async function save() {
    saving = true;
    rootError = '';
    try {
      const updated = await api.updateProject(project.id, { name, root });
      name = updated.name;
      root = updated.root;
      onupdate(updated);
      toast.success('Project saved');
    } catch (cause) {
      rootError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      saving = false;
    }
  }

  function revert() {
    name = project.name;
    root = project.root;
    rootError = '';
  }

  async function saveModelOverride() {
    savingModel = true;
    modelError = '';
    try {
      const updated = await call('patch', '/api/projects/{id}', {
        path: { id: project.id },
        json: { defaultModel: model, defaultReasoningEffort: effort }
      });
      savedModel = updated.defaultModel ?? model;
      savedEffort = updated.defaultReasoningEffort ?? effort;
      model = savedModel;
      effort = savedEffort;
      onupdate(updated);
      toast.success('Model override saved');
    } catch (cause) {
      modelError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      savingModel = false;
    }
  }

  async function resetModelOverride() {
    savingModel = true;
    modelError = '';
    try {
      const updated = await call('patch', '/api/projects/{id}', {
        path: { id: project.id },
        json: { defaultModel: '', defaultReasoningEffort: '' }
      });
      savedModel = '';
      savedEffort = '';
      model = '';
      effort = '';
      onupdate(updated);
      toast.success('Model override reset to Global');
    } catch (cause) {
      modelError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      savingModel = false;
    }
  }

  async function remove() {
    deleting = true;
    deleteError = '';
    try {
      await ondelete(project);
      confirmOpen = false;
    } catch (cause) {
      deleteError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      deleting = false;
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col gap-6 overflow-auto p-4 sm:gap-7 sm:p-6">
  <section class="grid gap-3">
    <h2 class="text-[14px] font-semibold text-fg-1">Repository Identity</h2>
    <div class="grid gap-4 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6">
      <Field class="flex flex-col gap-1.5">
        <FieldLabel class="text-[13px] text-fg-3">Name</FieldLabel>
        <Input class="field" bind:value={name} />
        <FieldDescription class="text-[13px] text-fg-4">Shown in the switcher and Session list. Does not rename the folder.</FieldDescription>
      </Field>
      <Field class="flex flex-col gap-1.5">
        <div class="flex items-end gap-2">
          <div class="flex min-w-0 flex-1 flex-col gap-1.5">
            <FieldLabel class="text-[13px] text-fg-3">Root folder</FieldLabel>
            <Input class="field font-mono" bind:value={root} />
          </div>
          <button class="btn ui-press shrink-0 max-sm:min-h-11" type="button" onclick={() => (pickerOpen = true)}>Browse…</button>
        </div>
        {#if rootError}
          <p class="text-[13px] text-status-failed" role="alert">{rootError}</p>
        {:else}
          <FieldDescription class="text-[13px] text-fg-4">Sessions keep their history. Project rules and design file are read from the new root.</FieldDescription>
        {/if}
      </Field>
      <div class="flex flex-wrap items-center gap-2">
        {#if dirty}
          <span class="flex items-center gap-2 text-[12px] text-fg-3" transition:fadeAt>
            <span class="h-1.5 w-1.5 rounded-full bg-status-needs" aria-hidden="true"></span>
            Unsaved changes
          </span>
        {/if}
        <span class="flex-1"></span>
        <button class="btn ui-press max-sm:min-h-11" type="button" disabled={!dirty || saving} onclick={revert}>Revert</button>
        <button class="btn btn-pri ui-press max-sm:min-h-11 disabled:shadow-none" type="button" disabled={!dirty || saving} onclick={save}>Save changes</button>
      </div>
    </div>
  </section>

  <section class="grid gap-3">
    <h2 class="text-[14px] font-semibold text-fg-1">Model defaults</h2>
    <div class="grid gap-4 rounded-2xl border border-[#FF7A3D]/35 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05),0_0_24px_rgb(255_122_61/0.06)] sm:p-6">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="grid min-w-0 flex-1 gap-1">
          <span class="text-[15px] font-semibold text-fg-1">Default Model Override</span>
          <span class="text-[12.5px] text-fg-3">Local overrides take precedence over Global defaults.</span>
        </div>
        <span
          class={overridden
            ? 'chip border-[#FF7A3D]/35 bg-[var(--accent-local-soft)] font-mono text-[11px] font-semibold text-[#FFB37A]'
            : 'chip border-border bg-surface-2 font-mono text-[11px] text-fg-3'}
        >{overridden ? 'Overrides Global' : 'Inherits Global default'}</span>
      </div>
      <div class="grid gap-3 sm:grid-cols-2">
        <div class="grid min-w-0 gap-1.5">
          <ModelPicker {models} value={model} label="Project model" onchange={chooseModel} />
        </div>
        <div class="grid min-w-0 gap-1.5">
          <span class="block text-[11px] font-medium leading-[18px] text-fg-3">Reasoning effort</span>
          <Select
            value={effort}
            options={effortOptions}
            label="Reasoning effort"
            placeholder={effortOptions.length ? 'Inherits Global default' : 'No reasoning options'}
            disabled={!effortOptions.length}
            onchange={(next) => (effort = next)}
          />
        </div>
      </div>
      {#if modelError}
        <p class="text-[13px] text-status-failed" role="alert">{modelError}</p>
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        {#if modelDirty}
          <span class="flex items-center gap-2 text-[12px] text-fg-3" transition:fadeAt>
            <span class="h-1.5 w-1.5 rounded-full bg-status-needs" aria-hidden="true"></span>
            Unsaved override
          </span>
        {/if}
        <span class="flex-1"></span>
        <button class="btn ui-press max-sm:min-h-11" type="button" disabled={!overridden || savingModel} onclick={resetModelOverride}>Reset to Global</button>
        <button class="btn btn-pri ui-press max-sm:min-h-11 disabled:shadow-none" type="button" disabled={!modelDirty || savingModel} onclick={saveModelOverride}>Save override</button>
      </div>
    </div>
  </section>

  <section class="grid gap-3">
    <h2 class="text-[14px] font-semibold text-fg-1">Danger Zone</h2>
    <div class="flex flex-col items-start gap-4 rounded-2xl border border-[#5a2a2a] bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:flex-row sm:items-center sm:p-6">
      <div class="grid min-w-0 flex-1 gap-1">
        <span class="text-[14px] font-semibold text-[#FCA5A5]">Delete project</span>
        <span class="text-[13px] text-fg-3">Removes it from Wick. Files in the folder are never deleted.</span>
        <span class="text-[13px] text-fg-4">{sessionCount} {sessionCount === 1 ? 'Session belongs' : 'Sessions belong'} to it.</span>
      </div>
      <button class="btn ui-press min-h-11 shrink-0 border-[#7a2e2e] text-status-failed max-sm:w-full max-sm:justify-center" type="button" onclick={() => {
        typed = '';
        deleteError = '';
        confirmOpen = true;
      }}>Delete project…</button>
    </div>
  </section>
</div>

<AlertDialog.Root bind:open={confirmOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Delete {project.name}?</AlertDialog.Title>
      <AlertDialog.Description>
        <span class="font-mono">{project.root}</span> · {sessionCount} {sessionCount === 1 ? 'Session' : 'Sessions'}.
        They stay stored on disk but are no longer listed, and files in the folder are never touched.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <Field class="flex flex-col gap-1.5">
      <FieldLabel class="text-[13px] text-fg-3">Project name</FieldLabel>
      <Input class="field" bind:value={typed} />
    </Field>
    {#if deleteError}
      <p class="text-[12px] text-status-failed" role="alert">{deleteError}</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <button class="btn btn-pri ui-press" type="button" disabled={typed !== project.name || deleting} onclick={remove}>Delete</button>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<FolderPicker bind:open={pickerOpen} start={root} onchoose={(path) => (root = path)} />
