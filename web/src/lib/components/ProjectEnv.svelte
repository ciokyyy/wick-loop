<script lang="ts">
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { api } from '$lib/api';
  import type { Project } from '$lib/api/types';
  import { Field, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as AlertDialog from './ui/alert-dialog';
  import Button from './ui/button.svelte';

  let { project }: { project: Project } = $props();

  let names = $state<string[]>([]);
  let error = $state('');
  let busy = $state('');
  let dialogOpen = $state(false);
  let editing = $state('');
  let name = $state('');
  let value = $state('');
  let saveError = $state('');
  let saving = $state(false);
  let revealed = $state<Record<string, boolean>>({});

  $effect(() => {
    const id = project.id;
    let cancelled = false;
    error = '';
    void (async () => {
      try {
        const loaded = await api.getProjectEnv(id);
        if (cancelled) return;
        names = loaded.names;
      } catch (cause) {
        if (cancelled) return;
        error = cause instanceof Error ? cause.message : String(cause);
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  function add() {
    editing = '';
    name = '';
    value = '';
    saveError = '';
    dialogOpen = true;
  }

  function edit(variable: string) {
    editing = variable;
    name = variable;
    value = '';
    saveError = '';
    dialogOpen = true;
  }

  async function copy(variable: string) {
    try {
      await navigator.clipboard.writeText(variable);
      toast.success('Copied');
    } catch {
      toast.error('Could not copy');
    }
  }

  async function save() {
    saving = true;
    saveError = '';
    try {
      const saved = await api.putProjectEnv(project.id, { [name]: value });
      names = saved.names;
      value = '';
      dialogOpen = false;
      toast.success('Variable saved');
    } catch (cause) {
      saveError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      saving = false;
    }
  }

  async function remove(variable: string) {
    busy = variable;
    error = '';
    try {
      const saved = await api.putProjectEnv(project.id, {}, [variable]);
      names = saved.names;
      toast.success('Variable removed');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = '';
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-auto p-4 sm:p-6">
  <section class="grid w-full max-w-2xl min-w-0 gap-3">
    <div class="flex flex-wrap items-center gap-2">
      <h2 class="text-[14px] font-semibold text-fg-1">Environment</h2>
      <span class="flex-1"></span>
      <Button variant="primary" onclick={add}>
        <Plus class="size-3.5" />
        Add variable
      </Button>
    </div>
    <p class="text-[12px] text-fg-3">
      Passed to MCP servers and Sessions in this Project. Values are write-only: once saved they
      cannot be read back.
    </p>
    {#if names.length}
      <ul class="divide-y divide-border overflow-hidden rounded-xl border border-border/80 bg-surface-1/80 shadow-card">
        {#each names as variable (variable)}
          <li class="flex min-w-0 flex-col gap-2 px-3 py-2.5 sm:flex-row sm:items-center">
            <div class="flex min-w-0 flex-1 items-center gap-2">
              <span
                class="grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface-2 text-fg-2"
              >
                <KeyRound class="size-4" />
              </span>
              <span class="min-w-0 flex-1 truncate font-mono text-[13px] text-fg-1">{variable}</span>
            </div>
            <div class="flex shrink-0 flex-wrap items-center gap-1.5 sm:justify-end">
              <span class="min-w-[76px] font-mono text-[12px] text-fg-4">
                {revealed[variable] ? 'Write-only' : '••••••••••'}
              </span>
              <span
                class="shrink-0 rounded-full border border-border px-1.5 py-px text-[10px] text-fg-3"
              >
                set
              </span>
              <button
                class="ui-press grid size-7 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
                type="button"
                aria-label={revealed[variable] ? `Hide ${variable}` : `Reveal ${variable}`}
                onclick={() => (revealed[variable] = !revealed[variable])}
              >
                {#if revealed[variable]}<EyeOff class="size-3.5" />{:else}<Eye class="size-3.5" />{/if}
              </button>
              <button
                class="ui-press grid size-7 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
                type="button"
                aria-label={`Copy ${variable}`}
                onclick={() => copy(variable)}
              >
                <Copy class="size-3.5" />
              </button>
              <button
                class="ui-press grid size-7 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
                type="button"
                aria-label={`Edit ${variable}`}
                onclick={() => edit(variable)}
              >
                <Pencil class="size-3.5" />
              </button>
              <button
                class="ui-press grid size-7 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-status-failed"
                type="button"
                aria-label={`Remove ${variable}`}
                disabled={busy !== ''}
                onclick={() => remove(variable)}
              >
                <Trash2 class="size-3.5" />
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {:else if !error}
      <p class="text-[12px] text-fg-3">No variables yet.</p>
    {/if}
    <p class="text-[11px] text-fg-4">
      Global-scope MCP servers run one process for every Project, so they never see this
      environment.
    </p>
    {#if error}
      <p class="text-[12px] text-status-failed" role="alert">{error}</p>
    {/if}
  </section>
</div>

<AlertDialog.Root bind:open={dialogOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>{editing ? `Replace ${editing}` : 'Add variable'}</AlertDialog.Title>
      <AlertDialog.Description>
        Values are write-only: the stored one is never shown again.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <Field class="flex flex-col gap-1.5">
      <FieldLabel class="text-[13px] text-fg-3">Name</FieldLabel>
      <Input class="field font-mono" bind:value={name} disabled={editing !== ''} />
    </Field>
    <Field class="flex flex-col gap-1.5">
      <FieldLabel class="text-[13px] text-fg-3">Value</FieldLabel>
      <PasswordInput bind:value autoComplete="off" class="relative block">
        <PasswordInputControl class="field w-full pr-10 font-mono" placeholder="Paste value" />
        <PasswordInputToggle
          aria-label="Show value"
          class="ui-press absolute top-1/2 right-1 grid size-8 -translate-y-1/2 place-items-center rounded-lg text-fg-3 hover:text-fg-1"
        >
          {#snippet children(state)}
            {#if state.visible}<EyeOff class="size-4" />{:else}<Eye class="size-4" />{/if}
          {/snippet}
        </PasswordInputToggle>
      </PasswordInput>
    </Field>
    {#if saveError}
      <p class="text-[12px] text-status-failed" role="alert">{saveError}</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <Button variant="primary" disabled={saving || name === ''} onclick={save}>
        Save variable
      </Button>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
