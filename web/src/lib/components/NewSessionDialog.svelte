<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import type { Model, Project } from '$lib/api/types';
  import { DialogBackdrop, DialogContent, DialogDescription, DialogTitle } from '@ui-sdk/svelte/dialog';
  import { Root as Dialog } from '$lib/components/ui/dialog';
  import { Field, FieldControl, FieldDescription, FieldGroup, FieldLabel } from '@ui-sdk/svelte/field';
  import Button from './ui/button.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import Icon from './Icon.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import Select from './Select.svelte';

  let {
    open = $bindable(false),
    projects,
    newProject = false,
    models = [],
    defaultModel = '',
    oncreate,
    onclone = async () => {}
  }: {
    open?: boolean;
    projects: Project[];
    newProject?: boolean;
    models?: Model[];
    defaultModel?: string;
    oncreate: (input: {
      projectId?: string;
      root?: string;
      model?: string;
      thoughtLevel?: string;
    }) => Promise<void> | void;
    onclone?: (repo: string, location: string) => Promise<void> | void;
  } = $props();

  let projectId = $state('');
  let root = $state('');
  let mode = $state<'new' | 'clone'>('new');
  let repo = $state('');
  let location = $state('');
  let model = $state('');
  let effort = $state('');
  const efforts = $derived(models.find((entry) => entry.id === model)?.efforts ?? []);
  $effect(() => { if (!efforts.includes(effort)) effort = efforts[0] ?? ''; });
  let error = $state('');
  let busy = $state(false);
  let pickRoot = $state(false);
  let pickLocation = $state(false);

  const cloneName = $derived(repoName(repo));
  const cloneInto = $derived(location.trim() ? `${location.trim().replace(/\/+$/, '')}/${cloneName}` : '');

  function repoName(value: string) {
    const last = value
      .trim()
      .replace(/\/+$/, '')
      .split(/[/:]/)
      .filter(Boolean)
      .at(-1) ?? '';
    return last.replace(/\.git$/, '');
  }

  const CLONE_LOCATION = 'wick.cloneLocation';

  async function defaultLocation() {
    const stored = localStorage.getItem(CLONE_LOCATION);
    if (stored) {
      location = stored;
      return;
    }
    const roots = await api.listFolders().catch(() => null);
    if (!location) location = roots?.[0]?.path ?? '~/projects';
  }

  $effect(() => {
    if (open) {
      projectId = projects[0]?.id ?? '';
      root = '';
      mode = 'new';
      repo = '';
      location = '';
      if (newProject) untrack(() => void defaultLocation());
      model = models.some((entry) => entry.id === defaultModel) ? defaultModel : models[0]?.id ?? '';
      error = '';
    }
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (newProject && mode === 'clone') {
      if (!repoName(repo) || !location.trim()) {
        error = 'Enter the repository URL and a location.';
        return;
      }
      busy = true;
      error = '';
      try {
        await onclone(repo.trim(), location.trim());
        localStorage.setItem(CLONE_LOCATION, location.trim());
        open = false;
      } catch (cause) {
        error = cause instanceof Error ? cause.message : String(cause);
      } finally {
        busy = false;
      }
      return;
    }
    const targetProject = root.trim() ? undefined : projectId;
    if (newProject && !root.trim()) {
      error = 'Enter the path of the Project to add.';
      return;
    }
    if (!targetProject && !root.trim()) {
      error = 'Choose a Project or enter a path.';
      return;
    }
    busy = true;
    error = '';
    try {
      await oncreate({
        projectId: targetProject,
        root: root.trim() || undefined,
        model: model || undefined,
        thoughtLevel: effort || undefined
      });
      open = false;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open>
  <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/60 backdrop-blur-[2px]" />
  <DialogContent
    class="ui-popup inset-auto left-1/2 top-1/2 z-50 flex max-h-[calc(100dvh-2rem)] w-[min(92vw,460px)] -translate-x-1/2 -translate-y-1/2 flex-col gap-4 overflow-y-auto rounded-3xl border border-white/[0.12] bg-surface-popover p-6 shadow-popover"
  >
    <div class="flex flex-col gap-1">
      <DialogTitle class="font-display text-[20px] font-bold tracking-[-0.02em] text-fg-1">
        {newProject ? 'Add project' : 'New session'}
      </DialogTitle>
      <DialogDescription class="text-[12px] text-fg-3">
        Create a Session in an existing Project or in a new Project by path.
      </DialogDescription>
    </div>

    <form class="flex flex-col gap-4" onsubmit={submit}>
      {#if newProject}
        <div class="flex border-b border-border" role="tablist" aria-label="Add project">
          <button class="flex-1 -mb-px border-b-2 border-transparent pt-1 pb-2 max-sm:min-h-11 text-center text-[13px] text-fg-3 aria-selected:border-brand aria-selected:font-semibold aria-selected:text-fg-1" type="button" role="tab" aria-selected={mode === 'new'} aria-controls="add-project-new" id="add-project-new-tab" onclick={() => (mode = 'new')}>Open folder</button>
          <button class="flex-1 -mb-px border-b-2 border-transparent pt-1 pb-2 max-sm:min-h-11 text-center text-[13px] text-fg-3 aria-selected:border-brand aria-selected:font-semibold aria-selected:text-fg-1" type="button" role="tab" aria-selected={mode === 'clone'} aria-controls="add-project-clone" id="add-project-clone-tab" onclick={() => (mode = 'clone')}>Clone from GitHub</button>
        </div>
      {/if}

      <FieldGroup class="flex flex-col gap-4">
        {#if projects.length && !newProject}
          <div class="flex flex-col gap-1.5 text-[13px] text-fg-3">
            Project
            <Select label="Project" value={projectId} disabled={!!root.trim()}
              options={projects.map((project) => ({ value: project.id, label: `${project.name} — ${project.root}` }))}
              onchange={(next) => (projectId = next)} />
          </div>
        {/if}

        {#if newProject && mode === 'clone'}
          <Field class="flex flex-col gap-1.5">
            <FieldLabel class="text-[13px] text-fg-3">Repository URL</FieldLabel>
            <FieldControl class="field border-brand/45 bg-surface-field font-mono" value={repo} oninput={(event) => (repo = event.currentTarget.value)} placeholder="https://github.com/you/name" />
            <FieldDescription class="text-[12px] text-fg-4">Private repos use your local git credentials.</FieldDescription>
          </Field>
          <Field class="flex flex-col gap-1.5">
            <div class="flex items-end gap-2">
              <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                <FieldLabel class="text-[13px] text-fg-3">Clone into</FieldLabel>
                <FieldControl class="field border-brand/45 bg-surface-field font-mono" value={location} oninput={(event) => (location = event.currentTarget.value)} placeholder="~/projects" />
              </div>
              <Button class="shrink-0" onclick={() => (pickLocation = true)}>Browse…</Button>
            </div>
            <FieldDescription class="text-[12px] text-fg-4">Folder name is taken from the repository.</FieldDescription>
          </Field>
          {#if cloneName}
            <div class="flex items-center gap-2 text-[13px] text-fg-3">
              <Icon name="git-branch" />
              <span>Clones into {cloneInto}</span>
            </div>
          {/if}
        {:else}
          <Field class="flex flex-col gap-1.5">
            <div class="flex items-end gap-2">
              <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                <FieldLabel class="text-[13px] text-fg-3">{newProject ? 'Folder' : 'Or add a Project by path'}</FieldLabel>
                <FieldControl class="field border-brand/45 bg-surface-field font-mono" value={root} oninput={(event) => (root = event.currentTarget.value)} placeholder="/home/you/Projects/name" />
              </div>
              {#if newProject}
                <Button class="shrink-0" onclick={() => (pickRoot = true)}>Browse…</Button>
              {/if}
            </div>
          </Field>
        {/if}

        {#if !newProject}
          <ModelPicker searchable {models} bind:value={model} />
          {#if efforts.length}
            <div class="flex flex-col gap-1.5 text-[12px] text-fg-3">
              Reasoning effort
              <Select label="Reasoning effort" value={effort} options={efforts.map((option) => ({ value: option, label: option }))}
                onchange={(next) => (effort = next)} />
            </div>
          {/if}
        {/if}
      </FieldGroup>

      {#if error}<p class="text-[12px] text-status-failed">{error}</p>{/if}

      <div class="flex justify-end gap-2">
        <Button onclick={() => (open = false)}>Cancel</Button>
        <Button variant="primary" type="submit" disabled={busy}>{newProject && mode === 'clone' ? 'Clone project' : 'Create'}</Button>
      </div>
    </form>
  </DialogContent>
</Dialog>

<FolderPicker bind:open={pickRoot} start={root} onchoose={(path) => (root = path)} />
<FolderPicker bind:open={pickLocation} start={location} onchoose={(path) => (location = path)} />
