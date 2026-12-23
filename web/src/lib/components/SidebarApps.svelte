<script lang="ts">
  import { appsStore, pluginForApp, refreshApps } from '$lib/apps/store.svelte';
  import { pluginStore, togglePlugin } from '$lib/plugins/store.svelte';
  import { resolveIcon } from '$lib/plugins/icons';
  import { appPath } from '$lib/apps/paths';
  import { toast } from '$lib/toast';

  const apps = $derived(
    appsStore.apps.flatMap((project) => {
      const plugin = pluginForApp(project, pluginStore.plugins);
      if (!plugin) return [];
      const manifest = plugin.manifest?.app;
      return [{
        project,
        plugin,
        title: manifest?.title ?? project.name,
        icon: resolveIcon(manifest?.icon ?? 'plug')
      }];
    })
  );

  async function archiveAllAndDisable(pluginId: string) {
    try {
      await togglePlugin(pluginId, false);
      await refreshApps();
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : String(cause));
    }
  }
</script>

{#if apps.length > 0}
  <section class="shrink-0 border-t border-white/[0.07] px-2 py-2" aria-label="Apps">
    <div class="px-1 pb-1 font-mono text-[10px] uppercase tracking-[0.12em] text-fg-4">Apps</div>
    <div class="flex flex-col gap-0.5">
      {#each apps as app (app.project.id)}
        <div class="flex min-w-0 flex-col gap-0.5">
          <a class="flex min-h-9 min-w-0 items-center gap-2 rounded-lg px-1.5 text-[12.5px] text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1" href={appPath(app.plugin.id)}>
            <span class="grid size-6 shrink-0 place-items-center rounded-md border border-white/[0.08] bg-surface-2 text-fg-3"><app.icon class="size-3.5" /></span>
            <span class="truncate">{app.title}</span>
            {#if app.plugin.throttled}
              <span class="ml-auto shrink-0 rounded-full border border-status-failed/40 px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-[0.08em] text-status-failed">Throttled</span>
            {:else}
              <span class="ml-auto size-1.5 shrink-0 rounded-full {app.plugin.active ? 'bg-status-done' : 'bg-fg-4'}" aria-hidden="true"></span>
            {/if}
          </a>
          {#if app.plugin.throttled}
            <button type="button" class="ml-8 self-start rounded-md px-1.5 py-1 text-[10.5px] font-medium text-status-failed transition-colors hover:bg-status-failed/10" onclick={() => void archiveAllAndDisable(app.plugin.id)}>Archive all + disable</button>
          {/if}
        </div>
      {/each}
    </div>
  </section>
{/if}
