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
  import { toast } from '$lib/toast';
  import { pluginStore, refreshPlugins } from '$lib/plugins/store.svelte';
  import * as AlertDialog from './ui/alert-dialog';
  import ScrollList from './ui/scroll-list.svelte';

  let { project }: { project: Project } = $props();

  const pluginId = $derived(project.appPluginId ?? '');
  const restartPending = $derived(
    pluginStore.plugins.find((plugin) => plugin.id === pluginId)?.restartPending ?? false
  );
  let names = $state<string[]>([]);
  let error = $state('');
  let busy = $state('');
  let dialogOpen = $state(false);

  let editing = $state('');
  let name = $state('');
  let value = $state('');
  let saveError = $state('');
  let saving = $state(false);

  $effect(() => {
    const id = pluginId;
    let cancelled = false;
    error = '';
    if (!id) {
      names = [];
      return;
    }
    void (async () => {
      try {
        const loaded = await api.getPluginSecrets(id);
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

  function edit(secret: string) {
    editing = secret;
    name = secret;
    value = '';
    saveError = '';
    dialogOpen = true;
  }

  async function copy(secret: string) {
    try {
      await navigator.clipboard.writeText(secret);
      toast.success('Copied');
    } catch {
      toast.error('Could not copy');
    }
  }

  async function save() {
    if (!pluginId) return;
    saving = true;
    saveError = '';
    try {
      const saved = await api.putPluginSecrets(pluginId, { [name]: value });
      names = saved.names;
      value = '';
      dialogOpen = false;
      toast.success('Secret saved');
      await refreshPlugins();
    } catch (cause) {
      saveError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      saving = false;
    }
  }

  async function remove(secret: string) {
    if (!pluginId) return;
    busy = secret;
    error = '';
    try {
      const saved = await api.putPluginSecrets(pluginId, {}, [secret]);
      names = saved.names;
      toast.success('Secret removed');
      await refreshPlugins();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = '';
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-auto p-4 sm:p-6">
  <section class="grid w-full max-w-[920px] min-w-0 gap-3">
    <div class="flex flex-wrap items-center gap-2">
      <h2 class="text-[14px] font-semibold text-fg-1">Server secrets</h2>
      <span class="flex-1"></span>
      <button class="btn btn-pri ui-press" type="button" onclick={add}>
        <Plus class="size-3.5" />
        Add secret
      </button>
    </div>
    <p class="text-[12px] text-fg-3">
      Passed to this App&#39;s server process as environment variables. Values are write-only: once
      saved they cannot be read back. Session env stays under Project Env and is not changed here.
    </p>
    {#if restartPending}
      <p
        class="rounded-xl border border-status-needs/40 bg-status-needs/10 px-3 py-2 text-[12px] text-status-needs"
        role="status"
      >
        Restart pending. Restart the App to pick up the latest server secrets.
      </p>
    {/if}
    {#if names.length}
      <ScrollList label="Server secrets" maxHeight="max-h-[280px]">
        <ul class="divide-y divide-border overflow-hidden rounded-xl border border-border/80 bg-surface-1/85 shadow-card">
          {#each names as secret (secret)}
            <li class="flex min-w-0 flex-col gap-2 px-3 py-2.5 sm:flex-row sm:items-center">
              <div class="flex min-w-0 flex-1 items-center gap-2">
                <span
                  class="grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface-2 text-fg-2"
                >
                  <KeyRound class="size-4" />
                </span>
                <span class="min-w-0 flex-1 truncate font-mono text-[13px] text-fg-1">{secret}</span>
              </div>
              <div class="flex shrink-0 flex-wrap items-center gap-1.5 sm:justify-end">
                <span class="min-w-[76px] font-mono text-[12px] text-fg-4">••••••••••</span>
                <span
                  class="shrink-0 rounded-full border border-border px-1.5 py-px text-[10px] text-fg-3"
                >
                  set
                </span>
                <button
                  class="ui-press touch-target grid size-8 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1 sm:size-7"
                  type="button"
                  aria-label={`Copy name ${secret}`}
                  onclick={() => copy(secret)}
                >
                  <Copy class="size-3.5" />
                </button>
                <button
                  class="ui-press touch-target grid size-8 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1 sm:size-7"
                  type="button"
                  aria-label={`Edit ${secret}`}
                  onclick={() => edit(secret)}
                >
                  <Pencil class="size-3.5" />
                </button>
                <button
                  class="ui-press touch-target grid size-8 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-status-failed sm:size-7"
                  type="button"
                  aria-label={`Remove ${secret}`}
                  disabled={busy !== ''}
                  onclick={() => remove(secret)}
                >
                  <Trash2 class="size-3.5" />
                </button>
              </div>
            </li>
          {/each}
        </ul>
      </ScrollList>
    {:else if !error}
      <p class="text-[12px] text-fg-3">No secrets yet.</p>
    {/if}
    {#if error}
      <p class="text-[12px] text-status-failed" role="alert">{error}</p>
    {/if}
  </section>
</div>

<AlertDialog.Root bind:open={dialogOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>{editing ? `Replace ${editing}` : 'Add secret'}</AlertDialog.Title>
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
      <button class="btn btn-pri ui-press" type="button" disabled={saving || name === ''} onclick={save}>Save secret</button>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
