<script lang="ts">
  import { onMount } from 'svelte';
  import type { PluginStatusDto } from '$lib/api/types';
  import { addExternal, fetchLogs, pluginStore, refreshPlugins, reloadPlugin, removeExternal, setDevMode, togglePlugin } from '$lib/plugins/store.svelte';
  import Switch from '$lib/components/ui/switch.svelte';
  import Button from '$lib/components/ui/button.svelte';

  const BUILTIN: Record<string, { title: string; description: string }> = {
    'plugin.design': { title: 'Design', description: 'FigCraft design canvas integration.' },
    'plugin.usage': { title: 'Usage', description: 'Provider usage and cost dashboards.' },
    'plugin.status': { title: 'Status', description: 'Daemon status, binaries and token health.' },
    'plugin.cache': { title: 'Prompt cache', description: 'Session prompt cache hit rate and cache page.' },
    'plugin.spec': { title: 'Spec', description: 'Spec build progress and Session links.' },
    'plugin.skills': { title: 'Skills', description: 'Workspace skills browser and management.' },
    'plugin.craft': { title: 'Craft apps', description: 'Craft app tools and configuration for Projects.' },
    'plugin.prompts': { title: 'Prompt templates', description: 'Prompt template editor in Settings.' },
    'plugin.personas': { title: 'Personas', description: 'Goldfish subagent personas.' },
    'plugin.transcribe': { title: 'Voice input', description: 'Speech-to-text voice notes in the Composer.' },
    'plugin.push': { title: 'Push notifications', description: 'Browser notifications for finished turns and errors.' },
    'plugin.titles': { title: 'Session titles', description: 'Automatic AI-generated Session titles.' },
    'plugin.supervision': { title: 'Subagent supervision', description: 'Spawn, steer, stop and collect Subagent Sessions.' },
    'harness.agy': { title: 'Antigravity', description: 'Google Antigravity harness provider.' },
    'harness.pi': { title: 'Pi', description: 'Pi coding agent harness provider.' },
    'harness.claude': { title: 'Claude Code', description: 'Claude Code harness provider.' }
  };

  const builtins = $derived(pluginStore.plugins.filter((plugin) => plugin.kind !== 'external'));
  const externals = $derived(pluginStore.plugins.filter((plugin) => plugin.kind === 'external'));
  let pathInput = $state('');
  let adding = $state(false);
  let addError = $state('');
  let logsFor = $state<string | null>(null);
  let logs = $state<string[]>([]);
  let logsError = $state('');
  let opError = $state('');
  let revisions = $state<Record<string, number>>({});
  let mutating = $state<Record<string, boolean>>({});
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

  async function run(action: () => Promise<void>) {
    opError = '';
    try {
      await action();
    } catch (cause) {
      opError = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function setSwitch(plugin: PluginStatusDto, patch: { enabled?: boolean; devMode?: boolean }) {
    const id = plugin.id;
    if (mutating[id]) return;
    opError = '';
    mutating = { ...mutating, [id]: true };
    try {
      if (patch.enabled !== undefined) await togglePlugin(id, patch.enabled);
      else if (patch.devMode !== undefined) await setDevMode(id, patch.devMode);
    } catch (cause) {
      opError = cause instanceof Error ? cause.message : String(cause);
      revisions = { ...revisions, [id]: (revisions[id] ?? 0) + 1 };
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
    } catch (cause) {
      addError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      adding = false;
    }
  }
</script>

{#snippet pluginHeader(plugin: PluginStatusDto)}
  <div class="flex min-w-0 items-start justify-between gap-3">
    <div class="min-w-0 flex-1">
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <h3 class="truncate text-sm font-semibold text-fg-1">{titleOf(plugin)}</h3>
        <code class="break-all text-xs text-fg-3">{plugin.id}</code>
        <span class="chip {badgeClass(badgeOf(plugin))}">{badgeOf(plugin)}</span>
      </div>
      <p class="mt-1 text-sm text-fg-3">{descOf(plugin)}</p>
      {#if plugin.error}
        <p class="mt-1 break-words text-xs text-status-failed">{plugin.error}</p>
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

<section class="h-full overflow-y-auto">
  <div class="mx-auto flex w-full max-w-[720px] flex-col gap-7 px-4 py-6 sm:px-6">
  {#if opError}
    <p class="rounded-xl border border-status-failed/40 bg-surface-1 px-3 py-2 text-sm text-status-failed" role="alert">{opError}</p>
  {/if}
  {#if pluginStore.error}
    <p class="rounded-xl border border-status-failed/40 bg-surface-1 px-3 py-2 text-sm text-status-failed" role="alert">{pluginStore.error}</p>
  {/if}

  <section class="flex flex-col gap-3">
    <h2 class="text-sm font-semibold text-fg-1">Built-in Plugins</h2>
    {#each builtins as plugin (plugin.id)}
      <article class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border bg-surface-1 p-4">
        {@render pluginHeader(plugin)}
      </article>
    {/each}
    {#if builtins.length === 0}
      <p class="text-sm text-fg-3">{pluginStore.loading ? 'Loading plugins...' : 'No built-in plugins.'}</p>
    {/if}
  </section>

  <section class="flex flex-col gap-3">
    <h2 class="text-sm font-semibold text-fg-1">External Plugins</h2>
    {#each externals as plugin (plugin.id)}
      <article class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border bg-surface-1 p-4">
        {@render pluginHeader(plugin)}
        <div class="flex flex-wrap items-center gap-2">
          {#if plugin.manifest?.hasDevUrl}
            <label class="flex items-center gap-2 text-xs text-fg-3">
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
          <Button aria-label={`Reload ${titleOf(plugin)}`} onclick={() => void run(() => reloadPlugin(plugin.id))}>Reload</Button>
          <Button aria-label={`Remove ${titleOf(plugin)}`} onclick={() => void run(() => removeExternal(plugin.id))}>Remove</Button>
        </div>
        {#if logsFor === plugin.id}
          <div class="min-w-0 rounded-xl border border-border bg-surface-0 p-3">
            {#if logsError}
              <p class="break-words text-xs text-status-failed">{logsError}</p>
            {:else if logs.length === 0}
              <p class="text-xs text-fg-3">No log lines.</p>
            {:else}
              <pre class="max-h-60 overflow-auto whitespace-pre-wrap break-words font-mono text-xs text-fg-2">{logs.join('\n')}</pre>
            {/if}
          </div>
        {/if}
      </article>
    {/each}
    {#if externals.length === 0}
      <p class="text-sm text-fg-3">No external plugins installed.</p>
    {/if}

    <form class="flex min-w-0 flex-col gap-2 rounded-2xl border border-border bg-surface-1 p-4" onsubmit={submitExternal}>
      <label class="text-sm font-medium text-fg-1" for="external-plugin-path">External plugin path</label>
      <div class="flex min-w-0 flex-col gap-2 sm:flex-row">
        <input
          id="external-plugin-path"
          class="field min-w-0 flex-1"
          placeholder="/path/to/plugin"
          bind:value={pathInput}
          disabled={adding}
        />
        <Button type="submit" variant="primary" disabled={adding}>Add plugin</Button>
      </div>
      {#if addError}
        <p class="break-words text-sm text-status-failed" role="alert">{addError}</p>
      {/if}
    </form>
  </section>
  </div>
</section>
