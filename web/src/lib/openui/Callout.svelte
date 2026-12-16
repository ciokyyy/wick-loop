<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    tone: z.enum(['info', 'ok', 'warn', 'error']),
    title: z.string(),
    body: z.string()
  });
</script>

<script lang="ts">
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';
  import Info from '@lucide/svelte/icons/info';
  import CheckCircle2 from '@lucide/svelte/icons/circle-check';
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import XCircle from '@lucide/svelte/icons/circle-x';

  let { props }: ComponentRenderProps<typeof schema> = $props();

  const TONES = {
    info: {
      icon: Info,
      bar: 'bg-[#60A5FA]',
      border: 'border-[#60A5FA]/30',
      text: 'text-[#60A5FA]'
    },
    ok: {
      icon: CheckCircle2,
      bar: 'bg-[#3ECF8E]',
      border: 'border-[#3ECF8E]/30',
      text: 'text-[#3ECF8E]'
    },
    warn: {
      icon: AlertTriangle,
      bar: 'bg-[#F5A524]',
      border: 'border-[#F5A524]/30',
      text: 'text-[#F5A524]'
    },
    error: {
      icon: XCircle,
      bar: 'bg-[#F25C66]',
      border: 'border-[#F25C66]/30',
      text: 'text-[#F25C66]'
    }
  } as const;

  const tone = $derived(TONES[props.tone as keyof typeof TONES] ?? TONES.info);
  const Icon = $derived(tone.icon);
</script>

<div class="flex min-w-0 overflow-hidden rounded-xl border bg-[#101826] {tone.border}" role="note">
  <span class="w-1 shrink-0 {tone.bar}" aria-hidden="true"></span>
  <div class="flex min-w-0 flex-1 gap-2.5 px-3.5 py-3">
    <Icon class="mt-0.5 size-4 shrink-0 {tone.text}" aria-hidden="true" />
    <div class="min-w-0 flex-1">
      {#if props.title}
        <div class="text-[12.5px] leading-snug font-semibold {tone.text}">{props.title}</div>
      {/if}
      {#if props.body}
        <p class="mt-0.5 text-[12.5px] leading-relaxed break-words text-fg-2">{props.body}</p>
      {/if}
    </div>
  </div>
</div>
