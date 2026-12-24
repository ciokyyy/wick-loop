<script lang="ts">
  import {
    Menu,
    MenuContent,
    MenuItem,
    MenuItemIcon,
    MenuTrigger
  } from '@ui-sdk/svelte/menu';
  import { toast } from '$lib/toast';
  import { holdToLift } from '$lib/hold';
  import { specPath } from '$lib/route';
  import type { Project, Session } from '$lib/api/types';
  import Copy from '@lucide/svelte/icons/copy';
  import FileText from '@lucide/svelte/icons/file-text';
  import Link from '@lucide/svelte/icons/link';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import { pushOverlay } from '$lib/overlayStack.svelte';
  let {
    session,
    project,
    baseUrl = '',
    children
  }: {
    session: Session | null;
    project: Project | null;
    baseUrl?: string;
    children?: import('svelte').Snippet;
  } = $props();

  let open = $state(false);

  $effect(() => {
    if (!open) return;
    return pushOverlay(() => {
      open = false;
    });
  });

  const row =
    'flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 transition-colors data-[highlighted]:bg-surface-hover-strong data-[highlighted]:text-fg-1';

  const link = $derived(
    session && project
      ? `${baseUrl || window.location.origin}/p/${project.id}/s/${session.id}`
      : window.location.href
  );
  const reference = $derived(
    [
      `Session: ${session?.title || 'Untitled'}`,
      `Project: ${project ? `${project.name} (${project.root})` : 'unknown'}`,
      `URL: ${link}`
    ].join('\n')
  );

  async function copy(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast.success(label);
    } catch {
      toast.error('Clipboard unavailable');
    }
  }

  function press(event: PointerEvent) {
    holdToLift(event, 450, {
      lift: () => (open = true),
      move: () => {},
      drop: () => {}
    });
  }
</script>

<Menu bind:open>
  <MenuTrigger>
    {#snippet render({ props })}
      <div
        {...props}
        class="min-w-0 flex-1"
        onpointerdown={press}
        oncontextmenu={(event) => {
          event.preventDefault();
          open = true;
        }}
      >
        {@render children?.()}
      </div>
    {/snippet}
  </MenuTrigger>
  <MenuContent
    side="bottom"
    align="start"
    class="ui-popup w-56 rounded-2xl border border-white/[0.14] bg-surface-popover/98 p-1.5 shadow-popover backdrop-blur-md"
  >
    <MenuItem
      value="copy-link"
      label="Copy link"
      class={row}
      onSelect={() => void copy(link, 'Copied link')}
    >
      <MenuItemIcon><Link class="size-4 shrink-0" /></MenuItemIcon>
      Copy link
    </MenuItem>
    <MenuItem
      value="copy-reference"
      label="Copy session reference"
      class={row}
      onSelect={() => void copy(reference, 'Copied reference')}
    >
      <MenuItemIcon><Copy class="size-4 shrink-0" /></MenuItemIcon>
      Copy session reference
    </MenuItem>
    {#if session && pluginStore.isEnabled('plugin.spec')}
      <MenuItem value="spec" label="Spec" class={row}>
        {#snippet render({ props })}
          <a {...props} href={specPath(session.projectId, session.id)}>
            <MenuItemIcon><FileText class="size-4 shrink-0" /></MenuItemIcon>
            Spec
          </a>
        {/snippet}
      </MenuItem>
    {/if}
  </MenuContent>
</Menu>

