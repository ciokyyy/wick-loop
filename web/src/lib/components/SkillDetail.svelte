<script lang="ts">
  import Copy from '@lucide/svelte/icons/copy';
  import { api } from '$lib/api';
  import { lineDiff } from '$lib/skilldiff';
  import type { SkillDetail as Detail, SkillHistory } from '$lib/api/types';
  import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '@ui-sdk/svelte/collapsible';
  import { toast } from '$lib/toast';
  import Icon from './Icon.svelte';
  import ScrollList from './ui/scroll-list.svelte';

  let { name, path = $bindable(''), onback }: {
    name: string;
    path?: string;
    onback: () => void;
  } = $props();

  let skill = $state<Detail | null>(null);
  let history = $state<SkillHistory | null>(null);
  let error = $state('');

  $effect(() => {
    error = '';
    skill = null;
    history = null;
    void (async () => {
      try {
        [skill, history] = await Promise.all([api.skillDetail(name), api.skillHistory(name)]);
        path = skill.path;
      } catch (cause) {
        error = String(cause);
      }
    })();
  });

  const when = (secs: number) => new Date(secs * 1000).toLocaleString();

  type Entry = { at: number; file: string; lines: { kind: 'same' | 'add' | 'del'; text: string }[] | null };

  function entries(list: SkillHistory, current: Detail): Entry[] {
    const main = list.backups.filter((backup) => backup.file === 'SKILL.md');
    let index = 0;
    return list.backups.map((backup) => {
      if (backup.file !== 'SKILL.md') return { at: backup.at, file: backup.file, lines: null };
      const after = index === 0 ? current.text : main[index - 1].text;
      index += 1;
      return { at: backup.at, file: backup.file, lines: lineDiff(backup.text, after).filter((line) => line.kind !== 'same') };
    });
  }

  async function copy() {
    if (!skill) return;
    try {
      await navigator.clipboard.writeText(skill.text);
      toast.success('Copied');
    } catch {
      toast.error('Could not copy');
    }
  }
</script>

<section class="flex min-h-0 flex-1 flex-col gap-4 overflow-auto bg-surface-0 p-4">
  {#if error}
    <p class="text-[13px] text-status-failed" role="alert">{error}</p>
  {/if}

  <div class="sticky top-0 z-10 -mx-4 -mt-4 flex items-center gap-2 border-b border-border/80 bg-surface-0/85 px-4 py-2 backdrop-blur-xl">
    <button
      class="ui-press touch-target grid size-8 shrink-0 place-items-center rounded-lg border border-border bg-surface-1/70 text-fg-2 transition-colors hover:bg-surface-2 hover:text-fg-1"
      aria-label="All skills"
      onclick={onback}
    >
      <Icon name="chevron-left" class="size-4" />
    </button>
    <span class="grid min-w-0 flex-1 gap-0.5">
      <span class="truncate text-[13px] font-semibold text-fg-1">{name}</span>
      <span class="truncate text-[11px] text-fg-3">{skill ? skill.description || 'Skill' : 'Loading…'}</span>
    </span>
    {#if skill}
      <span class="shrink-0 rounded-full border border-border px-2 py-0.5 text-[11px] text-fg-3">{skill.origin}</span>
    {/if}
  </div>

  {#if skill}
    <div class="overflow-hidden rounded-xl border border-code-border bg-code-bg shadow-[inset_0_1px_3px_rgb(0_0_0/0.35)]">
      <div class="flex items-center gap-2 border-b border-code-border/80 px-3 py-1.5">
        <span class="min-w-0 flex-1 truncate font-mono text-[11px] text-fg-4">SKILL.md</span>
        <button
          type="button"
          class="ui-press inline-flex items-center gap-1 rounded-md border border-border/70 bg-surface-1/70 px-2 py-0.5 text-[11px] text-fg-3 transition-colors hover:text-fg-1"
          aria-label="Copy skill content"
          onclick={copy}
        >
          <Copy class="size-3" />
          Copy
        </button>
      </div>
      <pre class="overflow-x-auto whitespace-pre-wrap p-3 font-mono text-[12px] leading-relaxed text-fg-2">{skill.text}</pre>
    </div>

    <div class="grid gap-1">
      <p class="px-2 pt-1.5 pb-1 text-[11px] font-medium text-fg-3">Files ({skill.files.length})</p>
      <ScrollList label="Skill files" maxHeight="max-h-[240px]">
        <div class="grid gap-1">
          {#each skill.files as file (file.path)}
            <Collapsible class="overflow-hidden rounded-lg border border-border/70 bg-surface-1/60">
              <CollapsibleTrigger class="group flex h-[36px] w-full items-center gap-2 px-3 text-left text-[12px] text-fg-2">
                <Icon name="file-text" class="size-4 shrink-0 text-fg-3" />
                <span class="min-w-0 flex-1 truncate">{file.path}</span>
                <Icon
                  name="chevron-down"
                  class="size-4 shrink-0 text-fg-4 transition-transform duration-[var(--dur-fast)] group-data-[open]:rotate-180"
                />
              </CollapsibleTrigger>
              <CollapsiblePanel>
                <pre class="mx-3 mb-3 overflow-x-auto whitespace-pre-wrap rounded-lg border border-code-border bg-code-bg p-3 font-mono text-[12px] text-fg-2">{file.text ?? 'Not text, or too large to show.'}</pre>
              </CollapsiblePanel>
            </Collapsible>
          {:else}
            <p class="px-3 py-2 text-[13px] text-fg-3">No supporting files.</p>
          {/each}
        </div>
      </ScrollList>
    </div>

    <div class="grid gap-2">
      <Collapsible defaultOpen>
        <CollapsibleTrigger class="group flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[11px] font-medium text-fg-3 transition-colors hover:text-fg-1">
          <span class="min-w-0 flex-1">Backups ({history?.backups.length ?? 0})</span>
          <Icon
            name="chevron-down"
            class="size-4 shrink-0 text-fg-4 transition-transform duration-[var(--dur-fast)] group-data-[open]:rotate-180"
          />
        </CollapsibleTrigger>
        <CollapsiblePanel>
          <div class="pt-2">
            <ScrollList label="Skill backups" maxHeight="max-h-[240px]">
              <div class="grid gap-2">
                {#if history}
                  {#each entries(history, skill) as entry (entry.at + entry.file)}
                    <div class="grid gap-1.5">
                      <p class="text-[12px] text-fg-3">{when(entry.at)} · {entry.file}</p>
                      {#if entry.lines === null}
                        <p class="text-[12px] text-fg-3">Supporting file changed. Text not kept.</p>
                      {:else if entry.lines.length === 0}
                        <p class="text-[12px] text-fg-3">No text change.</p>
                      {:else}
                        <div class="overflow-hidden rounded-lg border border-code-border bg-code-bg py-1.5 font-mono text-[12px]">
                          {#each entry.lines as line}
                            <span class={line.kind === 'add' ? 'diff-add block px-2.5 py-0.5' : 'diff-del block px-2.5 py-0.5'}>{line.kind === 'add' ? '+' : '-'} {line.text}</span>
                          {/each}
                        </div>
                      {/if}
                    </div>
                  {:else}
                    <p class="text-[13px] text-fg-3">No changes recorded.</p>
                  {/each}
                {/if}
              </div>
            </ScrollList>
          </div>
        </CollapsiblePanel>
      </Collapsible>
      {#if history && history.usage.length}
        <Collapsible>
          <CollapsibleTrigger class="group flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[12px] text-fg-3 transition-colors hover:text-fg-1">
            <span class="min-w-0 flex-1">Usage log ({history.usage.length})</span>
            <Icon
              name="chevron-down"
              class="size-4 shrink-0 text-fg-4 transition-transform duration-[var(--dur-fast)] group-data-[open]:rotate-180"
            />
          </CollapsibleTrigger>
          <CollapsiblePanel>
            <ScrollList
              label="Usage log"
              maxHeight="max-h-[240px]"
              class="mt-1 rounded-lg border border-code-border bg-code-bg"
            >
              <ul class="grid gap-0.5 py-1 font-mono text-[12px] text-fg-3">
                {#each history.usage as line}
                  <li class="px-2">{when(line.time)} · {line.op} · {line.result}</li>
                {/each}
              </ul>
            </ScrollList>
          </CollapsiblePanel>
        </Collapsible>
      {/if}
    </div>
  {:else if !error}
    <p class="text-[13px] text-fg-3">Loading…</p>
  {/if}
</section>
