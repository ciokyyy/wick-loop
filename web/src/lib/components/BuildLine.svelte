<script lang="ts">
  import { Progress, ProgressIndicator, ProgressTrack } from '@ui-sdk/svelte/progress';
  import type { BuildSummary } from '$lib/api/types';
  import { cn } from '$lib/utils';

  let {
    build,
    working = false,
    href
  }: { build: BuildSummary; working?: boolean; href: string } = $props();

  const QUIET_MS = 5 * 60 * 1000;
  const dimmed = $derived(!working && build.ageMs > QUIET_MS);
  const percent = $derived(build.total > 0 ? Math.round((build.done / build.total) * 100) : 0);
  const minutes = $derived(Math.floor(build.ageMs / 60_000));
</script>

<a
  class="flex h-6 items-center gap-2 rounded-md pr-2 pl-5 text-[10px] leading-none transition-colors hover:bg-white/[0.03]"
  data-testid="build-line"
  data-dimmed={dimmed ? 'true' : 'false'}
  aria-label={`Spec ${build.spec}: ${build.done} of ${build.total} done`}
  {href}
>
  <Progress value={percent} aria-hidden="true" class="block h-[3px] w-[120px] shrink-0 overflow-hidden rounded-full bg-surface-track">
    <ProgressTrack class="h-full w-full overflow-hidden rounded-full">
      <ProgressIndicator
  class={cn('block h-full rounded-full transition-[width] duration-[var(--dur-base)] ease-[var(--ease-out-expo)]', !dimmed && build.building ? 'bg-status-working' : 'bg-fg-4')}
        data-testid="build-bar"
      />
    </ProgressTrack>
  </Progress>
  <span class="font-mono tabular-nums text-fg-3">{build.done}/{build.total}</span>
  <span class={cn(dimmed ? 'text-fg-4' : build.building ? 'text-status-working' : 'text-fg-3')}>
    {build.building ? 'building' : 'idle'}
  </span>
  {#if build.parked > 0}
    <span class="text-status-needs">· {build.parked} parked</span>
  {/if}
  {#if minutes >= 5}
    <span class="ml-auto text-fg-4">{minutes}m</span>
  {/if}
</a>
