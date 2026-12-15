<script lang="ts">
  import { Dialog } from 'bits-ui';
  import { CornerDownLeft, MessageSquare, Search } from '@lucide/svelte';
  import type { Component } from 'svelte';
  import type { Session } from '$lib/api/types';
  import { cn } from '$lib/utils';
  import { fadeAt, rise } from '$lib/motion';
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
  let picked = $state(0);
  let field = $state<HTMLInputElement | null>(null);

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

  type Row = { key: string; label: string; group: string; hint?: string; icon?: Component<{ class?: string }>; run: () => void };

  function toRow(command: Command): Row {
    return { key: command.id, label: command.label, group: command.group, hint: command.hint, icon: command.icon, run: command.run };
  }

  const actions = $derived(matchedCommands.filter((command) => command.group === 'Actions'));
  const others = $derived(matchedCommands.filter((command) => command.group !== 'Actions'));

  const rows = $derived<Row[]>([
    ...actions.map(toRow),
    ...matchedSessions.map((session) => ({
      key: session.id,
      label: session.title,
      group: 'Sessions',
      hint: session.model,
      icon: MessageSquare,
      run: () => onsession(session)
    })),
    ...others.map(toRow)
  ]);

  const groups = $derived(
    rows.reduce<{ name: string; rows: { row: Row; index: number }[] }[]>((all, row, index) => {
      const last = all.at(-1);
      if (last?.name === row.group) last.rows.push({ row, index });
      else all.push({ name: row.group, rows: [{ row, index }] });
      return all;
    }, [])
  );

  $effect(() => {
    if (!open) return;
    query = '';
    picked = 0;
    const frame = requestAnimationFrame(() => field?.focus());
    return () => cancelAnimationFrame(frame);
  });

  $effect(() => {
    if (picked >= rows.length) picked = Math.max(0, rows.length - 1);
  });

  function move(step: number) {
    if (!rows.length) return;
    picked = (picked + step + rows.length) % rows.length;
    document.getElementById(`palette-row-${picked}`)?.scrollIntoView?.({ block: 'nearest' });
  }

  function take(row: Row | undefined) {
    if (!row) return;
    onclose();
    row.run();
  }
  function onkey(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') { event.preventDefault(); move(1); return; }
    if (event.key === 'ArrowUp') { event.preventDefault(); move(-1); return; }
    if (event.key === 'Enter') { event.preventDefault(); take(rows[picked]); }
  }
</script>

<Dialog.Root open={open} onOpenChange={(value) => { if (!value) onclose(); }}>
  <Dialog.Portal>
    <Dialog.Overlay forceMount>
      {#snippet child({ props })}
        {#if open}<div {...props} class="fixed inset-0 z-40 bg-black/50 backdrop-blur-[2px]" transition:fadeAt></div>{/if}
      {/snippet}
    </Dialog.Overlay>
    <Dialog.Content forceMount>
      {#snippet child({ props })}
        {#if open}
          <div
            {...props}
            class="fixed top-[16vh] left-1/2 z-50 flex max-h-[64vh] w-[min(92vw,600px)] -translate-x-1/2 flex-col overflow-hidden rounded-xl border border-border-strong bg-surface-1 shadow-popover"
            transition:rise
          >
            <Dialog.Title class="sr-only">Command palette</Dialog.Title>
            <div class="flex items-center gap-2.5 border-b border-border px-3.5">
              <Search class="size-4 shrink-0 text-fg-4" />
              <input
                bind:this={field}
                bind:value={query}
                role="combobox"
                aria-expanded="true"
                aria-controls="palette-list"
                aria-autocomplete="list"
                aria-label="Search Sessions and commands"
                class="h-11 min-w-0 flex-1 bg-transparent text-[13.5px] text-fg-1 placeholder:text-fg-4 focus:outline-none"
                placeholder="Search Sessions, views, actions…"
                onkeydown={onkey}
              />
              <kbd class="hidden shrink-0 rounded border border-border px-1.5 py-0.5 font-mono text-[10.5px] text-fg-4 sm:block">esc</kbd>
            </div>
            <div id="palette-list" role="listbox" aria-label="Results" class="min-h-0 flex-1 overflow-y-auto p-1.5">
              {#if rows.length === 0}
                <p class="px-2.5 py-8 text-center text-[13px] text-fg-3">No matches</p>
              {/if}
              {#each groups as group (group.name)}
                <p class="px-2.5 pt-2.5 pb-1 text-[10.5px] font-medium tracking-[0.08em] text-fg-4 uppercase">{group.name}</p>
                {#each group.rows as { row, index } (row.key)}
                  {@const Icon = row.icon}
                  <button
                    type="button"
                    id={`palette-row-${index}`}
                    role="option"
                    aria-selected={picked === index}
                    class={cn(
                      'flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors',
                      picked === index ? 'bg-surface-3 text-fg-1' : 'text-fg-2'
                    )}
                    onmouseenter={() => (picked = index)}
                    onclick={() => take(row)}
                  >
                    {#if Icon}<Icon class="size-4 shrink-0 text-fg-3" />{/if}
                    <span class="min-w-0 flex-1 truncate">{row.label}</span>
                    {#if row.hint}<span class="max-w-[45%] shrink-0 truncate font-mono text-[11px] text-fg-4">{row.hint}</span>{/if}
                    {#if picked === index}<CornerDownLeft class="size-3.5 shrink-0 text-fg-4" />{/if}
                  </button>
                {/each}
              {/each}
            </div>
          </div>
        {/if}
      {/snippet}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
