<script lang="ts">
  import {
    Command as CommandRoot,
    CommandEmpty,
    CommandGroup,
    CommandGroupLabel,
    CommandInput,
    CommandItem,
    CommandItemIcon,
    CommandItemText,
    CommandList,
    createCommandController
  } from '@ui-sdk/svelte/command';
  import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@ui-sdk/svelte/dialog';
  import CornerDownLeft from '@lucide/svelte/icons/corner-down-left';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import Search from '@lucide/svelte/icons/search';
  import { untrack } from 'svelte';
  import type { Component } from 'svelte';
  import type { Session } from '$lib/api/types';
  import '$lib/plugins/builtins';
  import { resolveSlot } from '$lib/plugins/slots.svelte';
  import { resolveIcon } from '$lib/plugins/types';

  export type Command = {
    id: string;
    label: string;
    group: string;
    hint?: string;
    icon?: Component<{ class?: string }>;
    run: () => void;
  };

  let {
    open = false,
    commands = [],
    sessions = [],
    onclose,
    onsession
  }: {
    open?: boolean;
    commands?: Command[];
    sessions?: Session[];
    onclose: () => void;
    onsession: (session: Session) => void;
  } = $props();

  let query = $state('');
  const palette = createCommandController();
  const needle = $derived(query.trim().toLowerCase());

  const slotCommands = $derived<Command[]>(
    resolveSlot('commandPalette.commands').map((item) => ({
      id: item.id,
      label: item.label,
      group: item.group,
      hint: item.hint,
      icon: resolveIcon(item.icon),
      run: item.run
    }))
  );
  const allCommands = $derived([...commands, ...slotCommands]);
  const matchedCommands = $derived(
    needle
      ? allCommands.filter((command) => `${command.group} ${command.label}`.toLowerCase().includes(needle))
      : allCommands
  );
  const matchedSessions = $derived(
    (needle
      ? sessions.filter((session) => `${session.title} ${session.model}`.toLowerCase().includes(needle))
      : sessions
    ).slice(0, needle ? 8 : 5)
  );

  type Row = { key: string; label: string; group: string; hint?: string; icon?: Component<{ class?: string }>; run: () => void; keywords: string[] };

  function toRow(command: Command): Row {
    return {
      key: `command:${command.id}`,
      label: command.label,
      group: command.group,
      hint: command.hint,
      icon: command.icon,
      run: command.run,
      keywords: [command.group, command.hint ?? '']
    };
  }

  const actions = $derived(matchedCommands.filter((command) => command.group === 'Actions'));
  const others = $derived(matchedCommands.filter((command) => command.group !== 'Actions'));

  const rows = $derived<Row[]>([
    ...actions.map(toRow),
    ...matchedSessions.map((session) => ({
      key: `session:${session.id}`,
      label: session.title,
      group: 'Sessions',
      hint: session.model,
      icon: MessageSquare,
      run: () => onsession(session),
      keywords: [session.model]
    })),
    ...others.map(toRow)
  ]);

  const groups = $derived.by(() => {
    const byName = new Map<string, { name: string; rows: Row[] }>();
    for (const row of rows) {
      const group = byName.get(row.group);
      if (group) group.rows.push(row);
      else byName.set(row.group, { name: row.group, rows: [row] });
    }
    return [...byName.values()];
  });

  $effect(() => {
    if (!open) return;
    query = '';
    palette.setValue(untrack(() => rows[0]?.key ?? null));
    const frame = requestAnimationFrame(() => {
      document.querySelector<HTMLInputElement>('[data-slot="dialog-content"] [data-slot="command-input"]')?.focus();
    });
    return () => cancelAnimationFrame(frame);
  });
  function take(row: Row | undefined) {
    if (!row) return;
    onclose();
    row.run();
  }
  function onAction(value: string) {
    take(rows.find((row) => row.key === value));
  }
</script>

<Dialog open={open} onOpenChange={(next) => { if (!next) onclose(); }}>
  <DialogBackdrop class="ui-backdrop fixed inset-0 z-40 bg-black/55 backdrop-blur-[3px]" />
  <DialogContent
    class="ui-popup fixed inset-x-0 top-[16vh] z-[60] mx-auto flex max-h-[64vh] w-[min(92vw,580px)] max-w-[580px] flex-col overflow-hidden rounded-2xl border border-border-strong bg-surface-1/95 p-0 text-fg-1 shadow-popover backdrop-blur-2xl"
    style="box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08), var(--shadow-popover);"
  >
    <DialogTitle class="sr-only">Command palette</DialogTitle>
    <CommandRoot
      bind:query
      controller={palette}
      onAction={onAction}
      class="flex min-h-0 w-full max-w-none flex-col rounded-none border-0 bg-transparent"
      onkeydown={(event) => {
        if (event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          onclose();
        }
      }}
    >
      <div class="flex shrink-0 items-center gap-2.5 border-b border-border px-4">
        <Search class="size-[17px] shrink-0 text-fg-3" />
        <CommandInput
          aria-label="Search Sessions and commands"
          placeholder="Search Sessions, views, actions…"
          class="h-13 w-full min-w-0 flex-1 border-0 bg-transparent px-0 text-[14px] text-fg-1 placeholder:text-fg-4 focus:outline-none"
        />
        <kbd class="shrink-0 rounded-md border border-border-strong bg-surface-2/80 px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-3">ESC</kbd>
      </div>
      <CommandList class="min-h-0 max-h-none flex-1 overflow-y-auto p-1.5">
        {#if rows.length === 0}
          <CommandEmpty class="px-3 py-9 text-center text-[13px] text-fg-3">No matches</CommandEmpty>
        {/if}
        {#each groups as group (group.name)}
          <CommandGroup class="pb-1">
            <CommandGroupLabel class="px-3 pt-2.5 pb-1.5 text-[10.5px] font-semibold tracking-[0.09em] text-fg-4 uppercase">{group.name}</CommandGroupLabel>
            {#each group.rows as row (row.key)}
              {@const Icon = row.icon}
              <CommandItem
                value={row.key}
                label={row.label}
                keywords={row.keywords}
                class="palette-row group relative flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-3 py-2 text-left text-[13px] text-fg-2 transition-colors before:absolute before:inset-y-1.5 before:left-0 before:w-0.5 before:rounded-full before:bg-fg-1 before:opacity-0 data-[highlighted]:bg-surface-3 data-[highlighted]:text-fg-1 data-[highlighted]:before:opacity-100"
              >
                {#if Icon}
                  <CommandItemIcon class="grid size-6 shrink-0 place-items-center rounded-md border border-border bg-surface-2/70 text-fg-3">
                    <Icon class="size-3.5" />
                  </CommandItemIcon>
                {/if}
                <CommandItemText class="min-w-0 flex-1 truncate [&_mark]:bg-transparent [&_mark]:font-semibold [&_mark]:text-inherit">{row.label}</CommandItemText>
                {#if row.hint}
                  {#if row.group === 'Sessions'}
                    <span class="max-w-[42%] shrink-0 truncate font-mono text-[11px] text-fg-4">{row.hint}</span>
                  {:else}
                    <kbd class="shrink-0 rounded border border-border-strong bg-surface-2/80 px-1.5 py-0.5 font-mono text-[10px] leading-none text-fg-3">{row.hint}</kbd>
                  {/if}
                {/if}
                <CornerDownLeft class="size-3.5 shrink-0 text-fg-4 opacity-0 group-data-[highlighted]:opacity-100" />
              </CommandItem>
            {/each}
          </CommandGroup>
        {/each}
      </CommandList>
      <div class="flex shrink-0 items-center justify-center gap-3 border-t border-border px-3 py-2 text-[11px] text-fg-4">
        <span><kbd class="font-mono text-fg-3">↑↓</kbd> Navigate</span>
        <span class="text-border-strong">·</span>
        <span><kbd class="font-mono text-fg-3">↵</kbd> Open</span>
        <span class="text-border-strong">·</span>
        <span><kbd class="font-mono text-fg-3">Esc</kbd> Close</span>
      </div>
    </CommandRoot>
  </DialogContent>
</Dialog>
