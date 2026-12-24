<script lang="ts">
  import { onMount } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import { Collapsible, CollapsiblePanel } from '@ui-sdk/svelte/collapsible';
  import { Field, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { SegmentedControl, SegmentedControlIndicator, SegmentedControlItem } from '@ui-sdk/svelte/segmented-control';
  import { toast } from '$lib/toast';
  import { fadeAt } from '$lib/motion';
  import type { PluginStatusDto } from '$lib/api/types';
  import { addExternal, fetchLogs, pluginStore, refreshPlugins, reloadPlugin, removeExternal, setDevMode, togglePlugin } from '$lib/plugins/store.svelte';
  import Switch from '$lib/components/ui/switch.svelte';
  import Button from '$lib/components/ui/button.svelte';
  import ScrollList from '$lib/components/ui/scroll-list.svelte';
  import Search from '@lucide/svelte/icons/search';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import EmptyState from './EmptyState.svelte';
  import * as AlertDialog from './ui/alert-dialog';
  const BUILTIN: Record<string, { title: string; description: string }> = {
    'plugin.usage': { title: 'Usage', description: 'Provider usage and cost dashboards.' },
    'plugin.status': { title: 'Status', description: 'Daemon status, binaries and token health.' },
    'plugin.cache': { title: 'Prompt cache', description: 'Session prompt cache hit rate and cache page.' },
    'plugin.spec': { title: 'Spec', description: 'Spec build progress and Session links.' },
    'plugin.skills': { title: 'Skills', description: 'Workspace skills browser and management.' },
    'plugin.craft': { title: 'Craft apps', description: 'Craft apps, FigCraft design canvas and plugin Skills.' },
    'plugin.prompts': { title: 'Prompt templates', description: 'Prompt template editor in Settings.' },
    'plugin.personas': { title: 'Personas', description: 'Goldfish subagent personas.' },
    'plugin.transcribe': { title: 'Voice input', description: 'Speech-to-text dictation in the Composer and Issue title or description.' },
    'plugin.push': { title: 'Push notifications', description: 'Browser notifications for milestones, errors and questions.' },
    'plugin.titles': { title: 'Session titles', description: 'Automatic AI-generated Session titles.' },
    'plugin.supervision': { title: 'Subagent supervision', description: 'Spawn, steer, stop and collect Subagent Sessions.' },
    'harness.agy': { title: 'Antigravity', description: 'Google Antigravity harness provider.' },
    'harness.pi': { title: 'Pi', description: 'Pi coding agent harness provider.' },
    'harness.claude': { title: 'Claude Code', description: 'Claude Code harness provider.' }
  };

  const KIND_FILTERS = [
    { key: 'all', label: 'All' },
    { key: 'builtin', label: 'Built-in' },
    { key: 'external', label: 'External' }
  ] as const;
  const STATUS_FILTERS = [
    { key: 'all', label: 'All' },
    { key: 'enabled', label: 'Enabled' },
    { key: 'error', label: 'Error' },
    { key: 'disabled', label: 'Disabled' }
  ] as const;

  const builtins = $derived(pluginStore.plugins.filter((plugin) => plugin.kind !== 'external'));
  const externals = $derived(pluginStore.plugins.filter((plugin) => plugin.kind === 'external'));
  const filteredBuiltins = $derived(builtins.filter((plugin) => matches(plugin)));
  const filteredExternals = $derived(externals.filter((plugin) => matches(plugin)));
  let search = $state('');
  let kindFilter = $state<string>('all');
  let statusFilter = $state<string>('all');
  let pathInput = $state('');
  let adding = $state(false);
  let addError = $state('');
  let logsFor = $state<string | null>(null);
  let logs = $state<string[]>([]);
  let logsError = $state('');
  let opError = $state('');
  let revisions = $state<Record<string, number>>({});
  let mutating = $state<Record<string, boolean>>({});
  let pendingRemove = $state<PluginStatusDto | null>(null);
  let removeOpen = $state(false);
  const isApp = (plugin: PluginStatusDto) => Boolean(plugin.manifest?.app || plugin.appProjectId);
  function askRemove(plugin: PluginStatusDto) {
    if (isApp(plugin)) {
      pendingRemove = plugin;
      removeOpen = true;
    } else void run(() => removeExternal(plugin.id), `Removed ${titleOf(plugin)}`);
  }
  async function confirmRemove() {
    const plugin = pendingRemove;
    pendingRemove = null;
    if (plugin) await run(() => removeExternal(plugin.id, true), `Removed ${titleOf(plugin)}`);
  }
  let logsSeq = 0;

  onMount(() => {
    if (!pluginStore.loaded) void refreshPlugins();
  });

  const titleOf = (plugin: PluginStatusDto) =>
    plugin.kind === 'external' ? (plugin.manifest?.title || plugin.id) : (BUILTIN[plugin.id]?.title || plugin.id);
  const descOf = (plugin: PluginStatusDto) =>
    plugin.kind === 'external'
      ? plugin.manifest?.version ? `Version ${plugin.manifest.version}` : 'External plugin'
      : (BUILTIN[plugin.id]?.description || 'Built-in plugin');
  const badgeOf = (plugin: PluginStatusDto) =>
    !plugin.enabled ? 'disabled'
    : plugin.state === 'crashed' || plugin.state === 'starting' ? plugin.state
    : plugin.devMode ? 'dev'
    : plugin.state || 'idle';
  const badgeClass = (state: string) =>
    state === 'running' ? 'text-status-done border-status-done/40' :
    state === 'crashed' ? 'text-status-failed border-status-failed/40' :
    state === 'starting' || state === 'dev' ? 'text-status-working border-status-working/40' :
    state === 'idle' ? 'text-status-needs border-status-needs/40' : 'text-fg-3';
  const dotClass = (plugin: PluginStatusDto) => {
    if (!plugin.enabled || plugin.state === 'disabled') return 'bg-fg-4';
    if (plugin.state === 'crashed' || plugin.error) return 'bg-status-failed';
    if (plugin.state === 'starting' || plugin.devMode) return 'bg-status-working';
    if (plugin.state === 'running') return 'bg-status-done';
    if (plugin.state === 'idle') return 'bg-status-needs';
    return 'bg-fg-4';
  };
  const matches = (plugin: PluginStatusDto) => {
    const query = search.trim().toLowerCase();
    if (query && !`${titleOf(plugin)} ${plugin.id} ${descOf(plugin)}`.toLowerCase().includes(query)) return false;
    if (kindFilter === 'builtin' && plugin.kind === 'external') return false;
    if (kindFilter === 'external' && plugin.kind !== 'external') return false;
    if (statusFilter === 'enabled' && !plugin.enabled) return false;
    if (statusFilter === 'disabled' && plugin.enabled) return false;
    if (statusFilter === 'error' && !(plugin.enabled && (plugin.state === 'crashed' || !!plugin.error))) return false;
    return true;
  };

  async function run(action: () => Promise<void>, successMessage: string) {
    opError = '';
    try {
      await action();
      toast.success(successMessage);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      opError = message;
      toast.error(message);
    }
  }

  async function setSwitch(plugin: PluginStatusDto, patch: { enabled?: boolean; devMode?: boolean }) {
    const id = plugin.id;
    if (mutating[id]) return;
    opError = '';
    mutating = { ...mutating, [id]: true };
    try {
      if (patch.enabled !== undefined) {
        await togglePlugin(id, patch.enabled);
        toast.success(`${titleOf(plugin)} ${patch.enabled ? 'enabled' : 'disabled'}`);
      } else if (patch.devMode !== undefined) {
        await setDevMode(id, patch.devMode);
        toast.success(`Developer mode ${patch.devMode ? 'on' : 'off'} for ${titleOf(plugin)}`);
      }
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      opError = message;
      revisions = { ...revisions, [id]: (revisions[id] ?? 0) + 1 };
      toast.error(message);
    } finally {
      mutating = { ...mutating, [id]: false };
    }
  }

  async function openLogs(plugin: PluginStatusDto) {
    const seq = ++logsSeq;
    if (logsFor === plugin.id) {
      logsFor = null;
      return;
    }
    logsFor = plugin.id;
    logs = [];
    logsError = '';
    try {
      const result = await fetchLogs(plugin.id);
      if (seq !== logsSeq || logsFor !== plugin.id) return;
      logs = result.lines;
    } catch (cause) {
      if (seq !== logsSeq || logsFor !== plugin.id) return;
      logsError = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function copyLogs() {
    try {
      await navigator.clipboard.writeText(logs.join('\n'));
      toast.success('Copied');
    } catch {
      toast.error('Could not copy logs');
    }
  }

  async function submitExternal(event: SubmitEvent) {
    event.preventDefault();
    const path = pathInput.trim();
    if (!path) {
      addError = 'Enter a plugin directory path.';
      return;
    }
    adding = true;
    addError = '';
    try {
      await addExternal(path);
      pathInput = '';
      toast.success('External plugin added');
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      addError = message;
      toast.error(message);
    } finally {
      adding = false;
    }
  }
</script>

{#snippet pluginHeader(plugin: PluginStatusDto)}
  <div class="flex min-w-0 items-start justify-between gap-3">
    <div class="min-w-0 flex-1">
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <span class="dot {dotClass(plugin)}" aria-hidden="true"></span>
        <h3 class="truncate text-[14px] font-semibold text-fg-1">{titleOf(plugin)}</h3>
        <code class="break-all text-[12px] text-fg-3">{plugin.id}</code>
        <span class="chip {badgeClass(badgeOf(plugin))}">{badgeOf(plugin)}</span>
      </div>
      <p class="mt-1 text-[13px] text-fg-4">{descOf(plugin)}</p>
      {#if plugin.error}
        <p class="mt-1 break-words text-[12px] text-status-failed">{plugin.error}</p>
      {/if}
    </div>
    <span class="shrink-0">
      {#key revisions[plugin.id] ?? 0}
        <Switch
          label={`Enable ${titleOf(plugin)}`}
          checked={plugin.enabled}
          disabled={mutating[plugin.id] ?? false}
          onchange={(checked) => void setSwitch(plugin, { enabled: checked })}
        />
      {/key}
    </span>
  </div>
{/snippet}

<section class="flex flex-col gap-6 p-4 [--brand:var(--accent-global)] [--brand-strong:var(--accent-global-strong)] [--ring:var(--accent-global)] sm:gap-7 sm:p-6">
  {#if opError}
    <p class="rounded-2xl border border-status-failed/40 bg-surface-1/90 px-4 py-3 text-[13px] text-status-failed" role="alert">{opError}</p>
  {/if}
  {#if pluginStore.error}
    <p class="rounded-2xl border border-status-failed/40 bg-surface-1/90 px-4 py-3 text-[13px] text-status-failed" role="alert">{pluginStore.error}</p>
  {/if}
  {#if pluginStore.loaded}
    {@render filterBar()}
  {/if}
  {@render builtinsSection()}
  {@render externalsSection()}
</section>

{#snippet filterBar()}
      <div class="flex flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:flex-row sm:items-center">
        <Input
          value={search}
          onValueChange={(value) => (search = value)}
          class="field min-w-0 flex-1"
          placeholder="Search plugins"
          aria-label="Search plugins"
        />
        <div class="flex flex-wrap items-center gap-2">
          <SegmentedControl
            aria-label="Filter plugins by kind"
            value={kindFilter}
            onValueChange={(value) => {
              if (value) kindFilter = value;
            }}
            class="flex h-8 max-sm:h-auto max-sm:min-h-11 items-center gap-0.5 border border-border/70 bg-surface-0/70 p-0.5 sm:flex-none"
          >
            <SegmentedControlIndicator class="rounded-md border border-[var(--accent-global)]/40 bg-[var(--accent-global-soft)] shadow-[0_0_12px_rgb(96_165_250/0.18)] transition-[left,width,top,height] duration-[var(--dur-base)] ease-[var(--ease-in-out-quint)]" />
            {#each KIND_FILTERS as filter (filter.key)}
              <SegmentedControlItem
                value={filter.key}
                class="flex h-full items-center justify-center whitespace-nowrap rounded-md px-2.5 text-[12px] font-medium transition-colors data-[checked]:text-fg-1 data-[unchecked]:text-fg-4 data-[unchecked]:hover:text-fg-2 max-sm:min-h-11 max-sm:min-w-11"
              >
                {filter.label}
              </SegmentedControlItem>
            {/each}
          </SegmentedControl>
          <SegmentedControl
            aria-label="Filter plugins by status"
            value={statusFilter}
            onValueChange={(value) => {
              if (value) statusFilter = value;
            }}
            class="flex h-8 max-sm:h-auto max-sm:min-h-11 items-center gap-0.5 border border-border/70 bg-surface-0/70 p-0.5 sm:flex-none"
          >
            <SegmentedControlIndicator class="rounded-md border border-[var(--accent-global)]/40 bg-[var(--accent-global-soft)] shadow-[0_0_12px_rgb(96_165_250/0.18)] transition-[left,width,top,height] duration-[var(--dur-base)] ease-[var(--ease-in-out-quint)]" />
            {#each STATUS_FILTERS as filter (filter.key)}
              <SegmentedControlItem
                value={filter.key}
                class="flex h-full items-center justify-center whitespace-nowrap rounded-md px-2.5 text-[12px] font-medium transition-colors data-[checked]:text-fg-1 data-[unchecked]:text-fg-4 data-[unchecked]:hover:text-fg-2 max-sm:min-h-11 max-sm:min-w-11"
              >
                {filter.label}
              </SegmentedControlItem>
            {/each}
          </SegmentedControl>
        </div>
      </div>
{/snippet}

{#snippet builtinsSection()}
    <section class="grid gap-3">
      <div class="flex items-center gap-2">
        <h2 class="text-[14px] font-semibold text-fg-1">Built-in Plugins</h2>
        <span class="chip text-fg-3">{filteredBuiltins.length}</span>
      </div>
      {#if filteredBuiltins.length > 0}
        {#key `${kindFilter}|${statusFilter}|${search}`}
          <div in:fadeAt|global={{ step: 'fast' }}>
            <ScrollList label="Built-in plugins" maxHeight="max-h-[320px]">
              <div class="flex flex-col gap-3">
                {#each filteredBuiltins as plugin (plugin.id)}
                  <article
                    class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] transition-colors duration-[var(--dur-micro)] hover:border-border-strong sm:p-6"
                  >
                    {@render pluginHeader(plugin)}
                  </article>
                {/each}
              </div>
            </ScrollList>
          </div>
        {/key}
      {/if}
      {#if builtins.length === 0}
{#if pluginStore.loading}
          <div class="flex items-center gap-2 text-[13px] text-fg-3" role="status" aria-label="Loading plugins">
            <span class="size-4 animate-spin rounded-full border-2 border-fg-4 border-t-transparent" aria-hidden="true"></span>
            <span>Loading plugins…</span>
          </div>
        {:else}
          <EmptyState icon={Puzzle} title="No built-in plugins." description="Built-in plugins appear here when the daemon reports them." />
        {/if}
      {:else if filteredBuiltins.length === 0}
<EmptyState icon={Search} title="No built-in plugins match these filters." description="Adjust the search or status filters to see more plugins." actionLabel="Clear filters" onaction={() => { search = ''; kindFilter = 'all'; statusFilter = 'all'; }} />
      {/if}
    </section>
{/snippet}

{#snippet externalCard(plugin: PluginStatusDto)}
              <article
                class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] transition-colors duration-[var(--dur-micro)] hover:border-border-strong sm:p-6"
              >
                {@render pluginHeader(plugin)}
                <div class="flex flex-wrap items-center gap-2">
                  {#if plugin.manifest?.hasDevUrl}
                    <label class="flex items-center gap-2 text-[13px] text-fg-3">
                      {#key revisions[plugin.id] ?? 0}
                        <Switch
                          label={`Developer mode for ${titleOf(plugin)}`}
                          checked={plugin.devMode}
                          disabled={mutating[plugin.id] ?? false}
                          onchange={(checked) => void setSwitch(plugin, { devMode: checked })}
                        />
                      {/key}
                      Developer mode
                    </label>
                  {/if}
                  <Button aria-label={`Logs for ${titleOf(plugin)}`} onclick={() => void openLogs(plugin)}>Logs</Button>
                  <Button aria-label={`Reload ${titleOf(plugin)}`} onclick={() => void run(() => reloadPlugin(plugin.id), `Reloaded ${titleOf(plugin)}`)}>Reload</Button>
                  <Button aria-label={`Remove ${titleOf(plugin)}`} onclick={() => askRemove(plugin)}>Remove</Button>
                </div>
                <Collapsible open={logsFor === plugin.id} class="min-w-0">
                  <CollapsiblePanel>
                    {#if logsFor === plugin.id}
                      <div class="min-w-0 rounded-xl border border-code-border bg-code-bg p-3">
                        <div class="mb-2 flex items-center justify-between gap-2">
                          <span class="font-mono text-[11px] font-medium uppercase tracking-[0.12em] text-fg-4">Logs</span>
                          {#if logs.length > 0}
                            <Button
                              size="sm"
                              variant="ghost"
                              aria-label={`Copy logs for ${titleOf(plugin)}`}
                              onclick={() => void copyLogs()}
                            >
                              <Copy size={12} aria-hidden="true" />
                              Copy
                            </Button>
                          {/if}
                        </div>
                        {#if logsError}
                          <p class="break-words font-mono text-xs text-status-failed">{logsError}</p>
                        {:else if logs.length === 0}
                          <p class="font-mono text-xs text-fg-3">No log lines.</p>
                        {:else}
                          <pre class="scroll-thin max-h-60 overflow-auto whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-fg-2">{logs.join('\n')}</pre>
                        {/if}
                      </div>
                    {/if}
                  </CollapsiblePanel>
                </Collapsible>
              </article>
{/snippet}

{#snippet externalsSection()}
    <section class="grid gap-3">
      <div class="flex items-center gap-2">
        <h2 class="text-[14px] font-semibold text-fg-1">External Plugins</h2>
        <span class="chip text-fg-3">{filteredExternals.length}</span>
      </div>
      {#if filteredExternals.length > 0}
        {#key `${kindFilter}|${statusFilter}|${search}`}
          <div in:fadeAt|global={{ step: 'fast' }}>
            <ScrollList label="External plugins" maxHeight="max-h-[260px]">
              <div class="flex flex-col gap-3">
                {#each filteredExternals as plugin (plugin.id)}
                {@render externalCard(plugin)}
                {/each}
              </div>
            </ScrollList>
          </div>
        {/key}
      {/if}
      {#if externals.length === 0}
<EmptyState icon={Puzzle} title="No external plugins installed." description="Install an external plugin below to extend Emberloop." />
      {:else if filteredExternals.length === 0}
<EmptyState icon={Search} title="No external plugins match these filters." description="Adjust the search or status filters to see more plugins." actionLabel="Clear filters" onaction={() => { search = ''; kindFilter = 'all'; statusFilter = 'all'; }} />
      {/if}

      {@render externalForm()}
    </section>
{/snippet}

{#snippet externalForm()}
      <form class="flex min-w-0 flex-col gap-4 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6" onsubmit={submitExternal}>
        <Field class="flex min-w-0 flex-col gap-2">
          <FieldLabel class="text-[13px] font-medium text-fg-3" for="external-plugin-path">External plugin path</FieldLabel>
          <div class="flex min-w-0 flex-col gap-2 sm:flex-row">
            <Input
              id="external-plugin-path"
              class="field min-w-0 flex-1"
              placeholder="/path/to/plugin"
              value={pathInput}
              onValueChange={(value) => (pathInput = value)}
              disabled={adding}
            />
            <Button type="submit" variant="primary" disabled={adding}>Add plugin</Button>
          </div>
        </Field>
        {#if addError}
          <p class="break-words text-sm text-status-failed" role="alert">{addError}</p>
        {/if}
      </form>
{/snippet}

<AlertDialog.Root bind:open={removeOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Remove {pendingRemove ? titleOf(pendingRemove) : ''}?</AlertDialog.Title>
      <AlertDialog.Description>
        Archives its App Sessions and keeps &lt;data_root&gt;/apps/{pendingRemove?.id ?? ''}/ on disk.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action onclick={confirmRemove}>Remove</AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
