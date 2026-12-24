<script lang="ts">
  import { onMount } from 'svelte';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plug from '@lucide/svelte/icons/plug';
  import Wrench from '@lucide/svelte/icons/wrench';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '$lib/toast';
  import { api } from '$lib/api';
  import type { BuiltinTool, McpServer, Project } from '$lib/api/types';
  import { fadeAt } from '$lib/motion';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import AddMcpServer from './AddMcpServer.svelte';
  import Button from './ui/button.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import Search from '@lucide/svelte/icons/search';
  import EmptyState from './EmptyState.svelte';
  import Switch from './ui/switch.svelte';

  let { project, onupdate }: { project: Project; onupdate: (project: Project) => void } = $props();

  const craftReady = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.craft'));
  let servers = $state<McpServer[]>([]);
  let builtins = $state<BuiltinTool[]>([]);
  let craftNames = $state<string[]>([]);
  let loading = $state(true);
  let busy = $state('');
  let error = $state('');
  /** Bumped after a failed save so the Switch remounts and shows the stored value again. */
  let revision = $state(0);
  let dialogOpen = $state(false);
  let editing = $state<McpServer | null>(null);

  async function reload() {
    try {
      const [list, tools, craft] = await Promise.all([
        api.listMcpServers(project.id),
        api.getProjectBuiltins(project.id),
        craftReady ? api.listCraft() : Promise.resolve([])
      ]);
      servers = list;
      builtins = tools;
      craftNames = craft.map((app) => app.name);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      loading = false;
    }
  }
  const shown = $derived(servers.filter((server) => !craftNames.includes(server.name)));
  const detail = (server: McpServer) =>
    [server.kind, server.command ? [server.command, ...server.args].join(' ') : server.url]
      .filter(Boolean)
      .join(' · ');
  let query = $state('');
  let enabledOnly = $state(false);
  const listed = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return shown.filter(
      (server) =>
        (!enabledOnly || server.enabled) &&
        (!needle ||
          `${server.name} ${server.summary} ${detail(server)} ${server.scope}`
            .toLowerCase()
            .includes(needle))
    );
  });

  async function saved() {
    await reload();
    try {
      const fresh = (project.kind === 'app' ? await api.listApps() : await api.listProjects()).find(
        (it) => it.id === project.id
      );
      if (fresh) onupdate(fresh);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    }
  }

  $effect(() => {
    void craftReady;
    void reload();
  });

  onMount(() => {
    const refresh = () => document.visibilityState === 'visible' && reload();
    document.addEventListener('visibilitychange', refresh);
    return () => document.removeEventListener('visibilitychange', refresh);
  });

  function add() {
    editing = null;
    dialogOpen = true;
  }

  function edit(server: McpServer) {
    editing = server;
    dialogOpen = true;
  }

  async function remove(server: McpServer) {
    if (busy) return;
    busy = server.name;
    error = '';
    try {
      await api.removeMcpServer(server.name);
      await saved();
      toast.success('MCP server removed');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = '';
    }
  }

  async function login(server: McpServer) {
    if (busy) return;
    const tab = window.open('', '_blank');
    if (!tab) {
      error = 'Allow pop-ups for this page, then press Log in again.';
      return;
    }
    busy = server.name;
    error = '';
    try {
      const { url } = await api.mcpLogin(server.name);
      tab.opener = null;
      tab.location.href = url;
    } catch (cause) {
      tab.close();
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = '';
    }
  }

  async function logout(server: McpServer) {
    if (busy) return;
    busy = server.name;
    error = '';
    try {
      await api.mcpLogout(server.name);
      await reload();
      toast.success('Logged out');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = '';
    }
  }

  async function toggle(server: McpServer) {
    if (busy) return;
    busy = server.name;
    error = '';
    const matches = (tool: (typeof project.tools)[number]) =>
      tool.name === server.name && (tool.kind ?? 'mcp') === 'mcp';
    const tools = project.tools.some(matches)
      ? project.tools.map((tool) => (matches(tool) ? { ...tool, enabled: !tool.enabled } : tool))
      : [...project.tools, { name: server.name, url: '', enabled: !server.enabled, kind: 'mcp' as const }];
    try {
      onupdate(await api.updateProject(project.id, { tools }));
      servers = servers.map((other) =>
        other.name === server.name ? { ...other, enabled: !other.enabled } : other
      );
      toast.success(`${server.name} ${server.enabled ? 'disabled' : 'enabled'}`);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
      revision += 1;
    } finally {
      busy = '';
    }
  }

  async function toggleBuiltin(tool: BuiltinTool) {
    if (busy) return;
    busy = tool.name;
    error = '';
    const matches = (entry: (typeof project.tools)[number]) =>
      entry.name === tool.name && (entry.kind ?? 'mcp') === 'builtin';
    const tools = project.tools.some(matches)
      ? project.tools.map((entry) => (matches(entry) ? { ...entry, enabled: !entry.enabled } : entry))
      : [...project.tools, { name: tool.name, url: '', enabled: !tool.enabled, kind: 'builtin' as const }];
    try {
      onupdate(await api.updateProject(project.id, { tools }));
      builtins = builtins.map((other) =>
        other.name === tool.name ? { ...other, enabled: !other.enabled } : other
      );
      toast.success(`${tool.name} ${tool.enabled ? 'disabled' : 'enabled'}`);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
      revision += 1;
    } finally {
      busy = '';
    }
  }
</script>

<div class="flex shrink-0 flex-col px-4 pt-4 pb-6 sm:px-6 sm:pt-6">
  <section class="grid w-full max-w-[920px] min-w-0 gap-3">
    <div class="flex flex-wrap items-center gap-2">
      <h2 class="text-[14px] font-semibold text-fg-1">MCP servers</h2>
      <span class="flex-1"></span>
      <Button variant="primary" onclick={add}>
        <Plus class="size-3.5" />
        Add MCP server
      </Button>
    </div>
    <div class="flex min-w-0 items-center gap-2">
      <Input
        class="field min-w-0 flex-1 text-[13px]"
        aria-label="Search MCP servers"
        placeholder="Search MCP servers…"
        bind:value={query}
      />
      <button
        type="button"
        class={`ui-press chip inline-flex min-h-8 max-sm:min-h-11 shrink-0 items-center px-3 text-[11px] font-medium transition-colors hover:border-border-strong hover:text-fg-1 ${enabledOnly ? 'border-border-strong bg-surface-3 text-fg-1 shadow-[inset_0_1px_0_rgb(255_255_255/0.06)]' : ''}`}
        aria-pressed={enabledOnly}
        onclick={() => (enabledOnly = !enabledOnly)}>Enabled only</button
      >
    </div>
    {#if loading}
<div class="flex items-center gap-2 text-[12px] text-fg-3" role="status" aria-label="Loading MCP servers">
        <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
        <span>Loading…</span>
      </div>
    {:else if shown.length}
      {#key `${query}|${enabledOnly}`}
        <div in:fadeAt|global={{ step: 'fast' }}>
          <ScrollList label="MCP servers" maxHeight="max-h-[300px]">
            <ul class="divide-y divide-border overflow-hidden rounded-xl border border-border/80 bg-surface-1/85 shadow-card">
              {#each listed as server (`${server.name}:${revision}`)}
                {@render serverRow(server)}
              {:else}
<li class="list-none">
                <EmptyState icon={Search} title="No MCP servers match these filters." description="Adjust the search or enabled filter to see more servers." actionLabel="Clear filters" onaction={() => { query = ''; enabledOnly = false; }} />
              </li>
              {/each}
            </ul>
          </ScrollList>
        </div>
      {/key}
    {:else if !error}
<EmptyState icon={Plug} title="No MCP servers are configured." description="Add a server in mcp.json or use Add MCP server above." />
    {/if}
    <p class="text-[11px] text-fg-4">
      Global servers are read from mcp.json at the daemon's config root. Every server is switched
      on or off per Project.
    </p>
    {#if error}
      <p class="text-[12px] text-status-failed" role="alert">{error}</p>
    {/if}
  </section>
  {@render builtinTools()}
</div>

{#snippet builtinTools()}
  <section class="grid w-full max-w-[920px] min-w-0 gap-3 pt-2">
    <div class="flex flex-wrap items-center gap-2">
      <h2 class="text-[14px] font-semibold text-fg-1">Built-in tools</h2>
      <span class="chip text-fg-3">{builtins.length}</span>
    </div>
    <p class="text-[12px] text-fg-3">Toggle built-in bridge tools for this Project.</p>
    {#if builtins.length}
      <ScrollList label="Built-in tools" maxHeight="max-h-[300px]">
        <ul class="divide-y divide-border overflow-hidden rounded-xl border border-border/80 bg-surface-1/85 shadow-card">
          {#each builtins as tool (`${tool.name}:${revision}`)}
            <li class="flex w-full min-w-0 items-center gap-2 px-3 py-2.5 transition-colors hover:bg-surface-2/50">
              <span class="relative grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface-2 text-fg-2">
                <Wrench class="size-4" />
                <span
                  class="absolute -top-0.5 -right-0.5 size-2 rounded-full border border-surface-1 {tool.enabled ? 'bg-status-done' : 'bg-fg-4'}"
                  title={tool.enabled ? 'Enabled' : 'Disabled'}
                  aria-hidden="true"
                ></span>
              </span>
              <span class="min-w-0 flex-1">
                <span class="block truncate font-mono text-[13px] text-fg-1">{tool.name}</span>
                <span class="block truncate text-[11px] text-fg-3" title={tool.description}>{tool.description}</span>
              </span>
              {#if !tool.available}
                <span class="shrink-0 rounded-full border border-border px-1.5 py-px text-[10px] text-fg-3">unavailable</span>
              {/if}
              <Switch
                label={`${tool.name} enabled`}
                checked={tool.enabled}
                disabled={busy !== '' || !tool.available}
                onchange={() => toggleBuiltin(tool)}
              />
            </li>
          {/each}
        </ul>
      </ScrollList>
    {/if}
  </section>
{/snippet}

{#snippet serverRow(server: McpServer)}
            <li class="flex w-full min-w-0 items-center gap-2 px-3 py-2.5 transition-colors hover:bg-surface-2/50">
              <span
                class="relative grid size-7 shrink-0 place-items-center rounded-lg border border-border bg-surface-2 text-fg-2"
              >
                <Plug class="size-4" />
                <span
                  class="absolute -top-0.5 -right-0.5 size-2 rounded-full border border-surface-1 {server.enabled
                    ? 'bg-status-done'
                    : 'bg-fg-4'}"
                  title={server.enabled ? 'Enabled' : 'Disabled'}
                  aria-hidden="true"
                ></span>
              </span>
              <span class="min-w-0 flex-1">
                <span class={`block truncate text-[13px] ${server.name.startsWith('plugin.') ? 'font-medium text-status-working' : 'text-fg-1'}`}>{server.name}</span>
                <span class="block truncate font-mono text-[10px] text-fg-3" title={server.summary}>
                  {detail(server)}
                </span>
              </span>
              <span
                class="shrink-0 rounded-full border border-border px-1.5 py-px text-[10px] text-fg-3"
              >
                {server.scope}
              </span>
              {#if server.can_login}
                <button
                  class="ui-press inline-flex shrink-0 items-center justify-center rounded-md border border-border px-2 py-0.5 max-sm:min-h-11 text-[11px] text-fg-2 hover:text-fg-1 disabled:opacity-50"
                  type="button"
                  disabled={busy !== ''}
                  aria-label={`${server.logged_in ? 'Log out of' : 'Log in to'} ${server.name}`}
                  onclick={() => (server.logged_in ? logout(server) : login(server))}
                >
                  {server.logged_in ? 'Log out' : 'Log in'}
                </button>
              {/if}
              <Switch
                label={`${server.name} enabled`}
                checked={server.enabled}
                disabled={busy !== ''}
                onchange={() => toggle(server)}
              />
              <button
                class="ui-press -m-1.5 flex shrink-0 items-center justify-center p-1.5 max-sm:m-0 max-sm:size-11 text-fg-3 hover:text-fg-1"
                type="button"
                aria-label={`Edit ${server.name}`}
                onclick={() => edit(server)}
              >
                <Pencil class="size-3.5" />
              </button>
              {#if server.gated}
                <button
                  class="ui-press -m-1.5 flex shrink-0 items-center justify-center p-1.5 max-sm:m-0 max-sm:size-11 text-fg-3 hover:text-status-failed"
                  type="button"
                  aria-label={`Remove ${server.name}`}
                  onclick={() => remove(server)}
                >
                  <Trash2 class="size-3.5" />
                </button>
              {/if}
            </li>
{/snippet}

<AddMcpServer bind:open={dialogOpen} {project} server={editing} onsave={saved} />
