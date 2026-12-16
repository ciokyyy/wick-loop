<script module lang="ts">
  import { z } from 'zod/v4';

  const cell = z.union([z.string(), z.number()]);

  export const schema = z.object({
    columns: z.array(z.string()),
    rows: z.array(z.array(cell))
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';

  let { props }: ComponentRenderProps<typeof schema> = $props();

  const columns = $derived(Array.isArray(props.columns) ? props.columns : []);
  const rows = $derived(Array.isArray(props.rows) ? props.rows : []);
</script>

<div class="min-w-0 overflow-x-auto rounded-xl border border-border/80 bg-[#0D1018]">
  <table class="w-full border-collapse text-left text-[12px]">
    <thead class="sticky top-0 z-10 bg-surface-2/70 backdrop-blur-sm">
      <tr>
        {#each columns as column, index (index)}
          <th
            scope="col"
            class="border-b border-border/70 px-3 py-2 font-mono text-[11px] font-medium tracking-[0.06em] text-fg-4 uppercase whitespace-nowrap"
          >{column}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as row, rowIndex (rowIndex)}
        <tr class="border-b border-border/50 transition-colors last:border-b-0 hover:bg-surface-2/60">
          {#each (Array.isArray(row) ? row : []) as value, cellIndex (cellIndex)}
            <td class="px-3 py-2 align-top font-mono text-[12px] text-fg-2 tabular-nums whitespace-nowrap">{value ?? ''}</td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
