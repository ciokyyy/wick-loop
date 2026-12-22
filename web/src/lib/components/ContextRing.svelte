<script lang="ts">
  import { contextPct, formatTokens } from '$lib/contextMeter';
  import { createSpring } from '$lib/motion';

  let { used = null, size = 0 }: { used?: number | null; size?: number } = $props();

  const R = 7.5;
  const C = 2 * Math.PI * R;
  const pct = $derived(contextPct({ used: used ?? 0, size }));
  const percent = $derived(pct === 0 && used !== null && used > 0 ? '<1%' : `${pct}%`);
  const label = $derived(
    used === null ? 'Context usage unavailable' : size > 0 ? `Context ${percent} · ${formatTokens(used)} of ${formatTokens(size)} tokens` : 'Context window unknown'
  );
  const springPct = createSpring(0, 'snappy');
  const dashOffset = $derived(C * (1 - springPct.current / 100));

  $effect(() => {
    springPct.target = pct;
  });
</script>

<span
  class="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-[12px] font-medium text-fg-label whitespace-nowrap tabular-nums sm:h-8"
  title={label}
  aria-label={label}
  role="img"
  data-testid="context-ring"
>
  <svg viewBox="0 0 20 20" class="h-4 w-4 -rotate-90 overflow-visible" aria-hidden="true">
    <circle cx="10" cy="10" r={R} fill="none" stroke="var(--surface-track)" stroke-width="2.4" />
    {#if size > 0 && used !== null}
      <circle
        cx="10"
        cy="10"
        r={R}
        fill="none"
        stroke="var(--brand)"
        stroke-width="2.4"
        stroke-linecap="round"
        stroke-dasharray={C}
        stroke-dashoffset={dashOffset}
      />
    {/if}
  </svg>
  <span>{size > 0 && used !== null ? percent : '–'}</span>
</span>
