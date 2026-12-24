<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import type { McpServer, McpServerRequest, Project } from '$lib/api/types';
  import { DialogBackdrop, DialogContent, DialogDescription, DialogTitle } from '@ui-sdk/svelte/dialog';
  import { Root as Dialog } from '$lib/components/ui/dialog';
  import { Field, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import { toast } from '$lib/toast';
  import Button from './ui/button.svelte';

  let {
    open = $bindable(false),
    project,
    server = null,
    onsave = () => {}
  }: {
    open?: boolean;
    project: Project;
    server?: McpServer | null;
    onsave?: () => void;
  } = $props();

  let mode = $state<'stdio' | 'http'>('stdio');
  let name = $state('');
  let command = $state('');
  let args = $state('');
  let url = $state('');
  let headers = $state('');
  let gated = $state(true);
  let saving = $state(false);
  let testing = $state(false);
  let result = $state('');
  let failed = $state(false);
  let error = $state('');


  $effect(() => {
    if (!open) return;
    untrack(() => {
      mode = server?.kind === 'http' ? 'http' : 'stdio';
      name = server?.name ?? '';
      command = server?.command ?? '';
      args = (server?.args ?? []).join(' ');
      url = server?.url ?? '';
      headers = Object.entries(server?.headers ?? {})
        .map(([key, value]) => `${key}: ${value}`)
        .join('\n');
      gated = server?.gated ?? true;
      result = '';
      failed = false;
      error = '';
    });
  });

  function headerMap(): Record<string, string> {
    const map: Record<string, string> = {};
    for (const line of headers.split('\n')) {
      const at = line.indexOf(':');
      if (at > 0) map[line.slice(0, at).trim()] = line.slice(at + 1).trim();
    }
    return map;
  }

  function request(): McpServerRequest {
    return mode === 'stdio'
      ? { name, command, args: args.split(/\s+/).filter(Boolean), gated, project: project.id }
      : { name, url, headers: headerMap(), gated, project: project.id };
  }

  async function test() {
    testing = true;
    result = '';
    failed = false;
    try {
      const answer = await api.testMcpServer(request());
      failed = Boolean(answer.error);
      result = answer.error ?? `Connected. ${answer.tools.length} tools found.`;
    } catch (cause) {
      failed = true;
      result = cause instanceof Error ? cause.message : String(cause);
    } finally {
      testing = false;
    }
  }

  async function save() {
    saving = true;
    error = '';
    try {
      if (server) await api.updateMcpServer(server.name, request());
      else await api.addMcpServer(request());
      onsave();
      open = false;
      toast.success(server ? 'MCP server saved' : 'MCP server added');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open>
  <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/60 backdrop-blur-[2px]" />
  <DialogContent
    class="ui-popup ui-drawer-bottom session-dialog fixed inset-0 z-50 m-auto flex h-fit max-h-[calc(100dvh-2rem)] w-[min(92vw,460px)] flex-col gap-4 overflow-y-auto rounded-2xl border border-border-strong bg-surface-2/95 p-5 backdrop-blur-2xl max-sm:inset-x-0 max-sm:top-auto max-sm:bottom-0 max-sm:m-0 max-sm:h-auto max-sm:max-h-[85dvh] max-sm:w-full max-sm:rounded-b-none max-sm:rounded-t-2xl max-sm:safe-pb"
    style="box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08), var(--shadow-popover)"
  >
    <div class="mx-auto -mt-1 mb-1 h-1 w-9 rounded-full bg-border-strong sm:hidden" aria-hidden="true"></div>
    <div class="flex flex-col gap-1">
      <DialogTitle class="text-[1.0625rem] font-semibold tracking-[-0.01em] text-fg-1">
        {server ? `Edit ${server.name}` : 'Add MCP server'}
      </DialogTitle>
      <DialogDescription class="text-[12px] text-fg-3">
        Servers are stored in mcp.json. A Project-only server is switched on per Project.
      </DialogDescription>
    </div>
    <div class="flex gap-2">
      <Button variant={mode === 'stdio' ? 'primary' : 'default'} onclick={() => (mode = 'stdio')}>
        Command (stdio)
      </Button>
      <Button variant={mode === 'http' ? 'primary' : 'default'} onclick={() => (mode = 'http')}>
        HTTP
      </Button>
    </div>
    <Field class="flex flex-col gap-1.5">
      <FieldLabel class="text-[13px] text-fg-3">Name</FieldLabel>
      <Input class="field" bind:value={name} disabled={Boolean(server)} />
    </Field>
    {#if mode === 'stdio'}
      <Field class="flex flex-col gap-1.5">
        <FieldLabel class="text-[13px] text-fg-3">Command</FieldLabel>
        <Input class="field font-mono" bind:value={command} />
      </Field>
      <Field class="flex flex-col gap-1.5">
        <FieldLabel class="text-[13px] text-fg-3">Arguments</FieldLabel>
        <Input class="field font-mono" bind:value={args} />
      </Field>
    {:else}
      <Field class="flex flex-col gap-1.5">
        <FieldLabel class="text-[13px] text-fg-3">URL</FieldLabel>
        <Input class="field font-mono" bind:value={url} />
      </Field>
      <Field class="flex flex-col gap-1.5">
        <FieldLabel class="text-[13px] text-fg-3">Headers, one per line</FieldLabel>
        <Textarea class="field font-mono" rows={3} bind:value={headers} />
      </Field>
    {/if}
    <fieldset class="grid gap-2 rounded-xl border border-border/80 bg-surface-1/70 p-3">
      <legend class="px-1 text-[13px] text-fg-3">Available to</legend>
      <label class="flex min-h-11 items-center gap-2 text-[13px] text-fg-1">
        <input type="radio" bind:group={gated} value={true} /> This project only
      </label>
      <label class="flex min-h-11 items-center gap-2 text-[13px] text-fg-1">
        <input type="radio" bind:group={gated} value={false} /> All projects (writes to mcp.json)
      </label>
    </fieldset>
    {#if result}
      <p class="text-[12px]" class:text-status-failed={failed} class:text-status-done={!failed}>
        {result}
      </p>
    {/if}
    {#if error}
      <p class="text-[12px] text-status-failed" role="alert">{error}</p>
    {/if}
    <p class="text-[11px] text-fg-4">A server that needs OAuth: save it, then press Log in.</p>
    <div class="flex flex-wrap items-center justify-end gap-2 max-sm:sticky max-sm:bottom-0 max-sm:bg-surface-2/95 max-sm:pt-1">
      <Button disabled={testing || !name} onclick={test}>
        {testing ? 'Testing…' : 'Test connection'}
      </Button>
      <Button onclick={() => (open = false)}>Cancel</Button>
      <Button variant="primary" disabled={saving || !name} onclick={save}>
        {server ? 'Save server' : 'Add server'}
      </Button>
    </div>
  </DialogContent>
</Dialog>
