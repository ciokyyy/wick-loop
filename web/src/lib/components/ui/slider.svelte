<script lang="ts">
  import {
    Slider,
    SliderControl,
    SliderIndicator,
    SliderThumb,
    SliderTrack
  } from '@ui-sdk/svelte/slider';

  let {
    value,
    min,
    max,
    step = 1,
    label,
    hint = '',
    format = (n: number) => String(n),
    presets = [],
    onchange
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    hint?: string;
    format?: (value: number) => string;
    presets?: number[];
    onchange?: (value: number) => void;
  } = $props();

  let dragging = $state<number | null>(null);
  const shown = $derived(dragging ?? value);
  const single = (next: number | number[]) => (Array.isArray(next) ? (next[0] ?? value) : next);
</script>

<div class="grid gap-2">
  <div class="flex items-center justify-between gap-3 text-xs text-fg-3">
    <span>{label}</span>
    <span class="font-medium tabular-nums text-fg-1">{format(shown)}</span>
  </div>
  <Slider
    {min}
    {max}
    {step}
    value={shown}
    onValueChange={(next) => {
      dragging = single(next);
    }}
    onValueCommit={(next) => {
      const committed = single(next);
      dragging = null;
      onchange?.(committed);
    }}
  >
    <SliderControl class="flex h-5 w-full items-center">
      <SliderTrack class="relative h-1.5 w-full rounded-full bg-surface-3 shadow-[inset_0_1px_2px_rgb(0_0_0/0.45)]">
        <SliderIndicator class="rounded-full bg-gradient-to-r from-brand to-brand-strong" />
        <SliderThumb
          index={0}
          aria-label={label}
          class="slider-thumb h-4 w-4 rounded-full border border-border-strong bg-fg-1 shadow-card transition-shadow focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-surface-0"
        />
      </SliderTrack>
    </SliderControl>
  </Slider>
  {#if hint}<p class="text-xs text-fg-3">{hint}</p>{/if}
  {#if presets.length}
    <div class="seg w-fit" role="group" aria-label={`${label} presets`}>
      {#each presets as preset (preset)}
        <button
          type="button"
          aria-pressed={shown === preset}
          onclick={() => {
            dragging = null;
            onchange?.(preset);
          }}
        >{format(preset)}</button>
      {/each}
    </div>
  {/if}
</div>
