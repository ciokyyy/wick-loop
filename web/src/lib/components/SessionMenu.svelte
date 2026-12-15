<script lang="ts">
  import * as Popover from '$lib/components/ui/popover';
  import { holdToLift } from '$lib/hold';
  import { specPath } from '$lib/route';
  import type { Project, Session } from '$lib/api/types';
  import { Copy, FileText, Link } from '@lucide/svelte';
  import { pluginStore } from '$lib/plugins/store.svelte';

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
  let copied = $state('');

  const row =
    'flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12px] text-fg-2 transition-colors hover:bg-surface-1 hover:text-fg-1';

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

  async function copy(text: string, which: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = which;
    } catch {
      copied = '';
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

<Popover.Root bind:open>
  <Popover.Trigger>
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
  </Popover.Trigger>
  <Popover.Content side="bottom" align="start" class="pop-panel w-56 rounded-xl border border-border-strong bg-surface-2/95 p-1.5 shadow-popover backdrop-blur-md">
    <button type="button" role="menuitem" class={row} onclick={() => void copy(link, 'link')}>
      <Link class="size-4 shrink-0" />{copied === 'link' ? 'Copied link' : 'Copy link'}
    </button>
    <button type="button" role="menuitem" class={row} onclick={() => void copy(reference, 'reference')}>
      <Copy class="size-4 shrink-0" />{copied === 'reference' ? 'Copied reference' : 'Copy session reference'}
    </button>
    {#if session && pluginStore.isEnabled('plugin.spec')}
      <a role="menuitem" class={row} href={specPath(session.projectId, session.id)}>
        <FileText class="size-4 shrink-0" />Spec
      </a>
    {/if}
  </Popover.Content>
</Popover.Root>
