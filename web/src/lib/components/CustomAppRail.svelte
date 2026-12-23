<script lang="ts">
  import type { Snippet } from 'svelte';
  import { appSettingsPath } from '$lib/apps/paths';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Search from '@lucide/svelte/icons/search';
  import Settings from '@lucide/svelte/icons/settings';

  let {
    pluginId,
    appTitle = 'App',
    onpalette,
    children
  }: {
    pluginId: string;
    appTitle?: string;
    onpalette: () => void;
    children?: Snippet;
  } = $props();
</script>

<div class="flex h-[100dvh] min-h-[100dvh] w-full overflow-hidden bg-surface-0" data-testid="custom-app-rail" data-layout="custom">
  <aside class="flex w-11 shrink-0 flex-col items-center gap-1 border-r border-white/[0.07] bg-sidebar py-2" aria-label="App rail">
    <a class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" href="/" aria-label="Back to Wick" title="Back to Wick">
      <ChevronLeft class="size-4" />
    </a>
    <button type="button" class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" aria-label="Command palette" title="Command palette" onclick={onpalette}>
      <Search class="size-4" />
    </button>
    <a class="ui-press grid size-8 shrink-0 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1" href={appSettingsPath(pluginId, 'general')} aria-label="App settings" title="App settings">
      <Settings class="size-4" />
    </a>
    <span class="sr-only">{appTitle}</span>
  </aside>
  <main class="flex min-w-0 flex-1 flex-col overflow-hidden safe-pl safe-pr">
    {@render children?.()}
  </main>
</div>
