<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    actions: z.array(
      z.object({
        label: z.string(),
        prompt: z.string()
      })
    )
  });

  export const OPENUI_ACTION = Symbol('openui-action');
  export type OpenUIActionResult = { ok: true } | { ok: false; message?: string };
  export type OpenUIAction = (prompt: string) => OpenUIActionResult | void | Promise<OpenUIActionResult | void>;
</script>

<script lang="ts">
  import { getContext } from 'svelte';
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';

  let { props }: ComponentRenderProps<typeof schema> = $props();
  const trigger = getContext<OpenUIAction | undefined>(OPENUI_ACTION);
  const actions = $derived(Array.isArray(props.actions) ? props.actions : []);

  function run(prompt: string) {
    if (typeof prompt !== 'string' || prompt.trim().length === 0) return;
    void trigger?.(prompt);
  }
</script>

<div class="flex min-w-0 flex-wrap items-center gap-2">
  {#each actions as action, index (index)}
    <button
      type="button"
      class="ui-press ui-focus-ring inline-flex min-h-11 items-center justify-center rounded-full border border-border-strong/70 bg-surface-2/85 px-3.5 text-[12px] font-medium text-fg-1 transition-colors hover:border-brand/50 hover:bg-surface-3 sm:min-h-9"
      onclick={() => run(action?.prompt ?? '')}
    >{action?.label ?? ''}</button>
  {/each}
</div>
