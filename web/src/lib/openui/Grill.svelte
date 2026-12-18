<script module lang="ts">
  import { z } from 'zod/v4';

  export const schema = z.object({
    title: z.string(),
    questions: z.array(
      z.object({
        question: z.string(),
        helper: z.string().optional(),
        options: z.array(
          z.object({
            label: z.string(),
            detail: z.string().optional(),
            recommended: z.boolean().optional()
          })
        )
      })
    )
  });
</script>

<script lang="ts">
  import { getContext } from 'svelte';
  import type { ComponentRenderProps } from '@openuidev/svelte-lang';
  import { OPENUI_ACTION } from './ActionBar.svelte';

  let { props }: ComponentRenderProps<typeof schema> = $props();
  const trigger = getContext<((prompt: string) => void | Promise<void>) | undefined>(OPENUI_ACTION);
  const questions = $derived(Array.isArray(props.questions) ? props.questions : []);
  const title = $derived(props.title || 'Grill');

  type AnswerState = { choice: number | null; text: string; skipped: boolean };
  let step = $state(0);
  let answers = $state<Record<number, AnswerState>>({});
  let finalText = $state('');
  let submitted = $state(false);

  const atFinal = $derived(step >= questions.length);
  const current = $derived(step < questions.length ? questions[step] : undefined);
  const currentAnswer = $derived(answers[step] ?? { choice: null, text: '', skipped: false });
  const answeredCount = $derived(
    questions.reduce((count, _q, index) => {
      const answer = answers[index];
      return count + (answer && (answer.skipped || answer.choice !== null || answer.text.trim()) ? 1 : 0);
    }, 0)
  );
  const canSend = $derived(
    currentAnswer.choice !== null || currentAnswer.text.trim().length > 0
  );

  function optionLetter(index: number) {
    return String.fromCharCode(65 + index);
  }

  function choose(index: number) {
    answers[step] = { ...currentAnswer, choice: index, skipped: false };
  }

  function typeAnswer(value: string) {
    answers[step] = { ...currentAnswer, choice: null, text: value, skipped: false };
  }

  function skip() {
    answers[step] = { choice: null, text: '', skipped: true };
    step += 1;
  }

  function send() {
    if (!canSend) return;
    step += 1;
  }

  function back() {
    if (step > 0) step -= 1;
  }

  function answerLine(index: number) {
    const question = questions[index];
    const answer = answers[index];
    if (!question) return '';
    if (!answer || answer.skipped) return `${index + 1}. ${question.question}: skipped`;
    if (answer.text.trim()) return `${index + 1}. ${question.question}: custom answer — ${answer.text.trim()}`;
    const option = question.options?.[answer.choice ?? -1];
    if (!option) return `${index + 1}. ${question.question}: skipped`;
    const letter = optionLetter(answer.choice ?? 0);
    return `${index + 1}. ${question.question}: ${letter} · ${option.label}${option.detail ? ` — ${option.detail}` : ''}`;
  }

  function submit() {
    const lines = [`Grill answers: ${title}`];
    for (let index = 0; index < questions.length; index += 1) lines.push(answerLine(index));
    if (finalText.trim()) lines.push(`Broader clarification: ${finalText.trim()}`);
    submitted = true;
    void trigger?.(lines.join('\n'));
  }
</script>

<div
  class="min-w-0 overflow-hidden rounded-2xl border border-white/[0.10] bg-[#11141D] shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]"
  data-testid="grill"
>
  <div class="flex min-w-0 items-center gap-2 border-b border-white/[0.06] px-3 py-2">
    <span class="size-1.5 shrink-0 rounded-full bg-[#FF7A3D]" aria-hidden="true"></span>
    <span class="shrink-0 font-mono text-[10px] font-medium tracking-[0.12em] text-[#FFB37A] uppercase">Grill</span>
    <span class="min-w-0 flex-1 truncate font-display text-[13px] font-semibold text-fg-1">{title}</span>
    <span class="shrink-0 font-mono text-[10px] text-fg-3 tabular-nums">
      {submitted ? `${questions.length}/${questions.length} sent` : `${answeredCount}/${questions.length} answered`}
    </span>
  </div>

  <div class="flex gap-1 px-3 pt-2">
    {#each questions as _q, index (index)}
      <span
        class="h-1 min-w-0 flex-1 rounded-full {submitted || index < step || answers[index]?.skipped || answers[index]?.choice !== null || answers[index]?.text.trim()
          ? 'bg-[#3ECF8E]'
          : index === step
            ? 'bg-[#FF7A3D]'
            : 'bg-white/[0.10]'}"
      ></span>
    {/each}
  </div>

  <div class="px-3 py-3">
    {#if submitted}
      <div class="mb-2 flex items-center gap-2 text-[13px] font-semibold text-[#5CE0A4]">
        <span class="flex size-4 items-center justify-center rounded-full bg-[#3ECF8E]/15 text-[10px]">✓</span>
        Answers sent to the agent
      </div>
      <ol class="space-y-1.5 text-[12.5px] leading-snug text-fg-2">
        {#each questions as _q, index (index)}
          <li>{answerLine(index)}</li>
        {/each}
      </ol>
      {#if finalText.trim()}
        <p class="mt-2 border-t border-white/[0.06] pt-2 text-[12.5px] leading-snug text-fg-2">
          <span class="text-fg-3">Broader clarification:</span> {finalText.trim()}
        </p>
      {/if}
    {:else if atFinal}
      <div class="mb-2 font-mono text-[10px] tracking-[0.08em] text-[#FFB37A] uppercase">Before you send</div>
      <label class="block text-[14px] leading-snug font-semibold text-fg-1" for="grill-final">
        Anything else to clarify?
      </label>
      <p class="mt-1 text-[12px] leading-5 text-fg-3">Optional broader context not tied to a single question.</p>
      <textarea
        id="grill-final"
        class="mt-2 min-h-20 w-full resize-none rounded-xl border border-white/[0.10] bg-[#0D0F16] px-2.5 py-2 text-[13px] leading-5 text-fg-1 outline-none placeholder:text-fg-4 focus:border-[#FF7A3D]/60"
        placeholder="Type a broader clarification…"
        bind:value={finalText}
      ></textarea>
      <div class="mt-2.5 flex items-center gap-2">
        <button type="button" class="min-h-9 rounded-lg px-2.5 text-[12px] text-fg-3 hover:text-fg-1" onclick={back}>Back</button>
        <span class="min-w-0 flex-1"></span>
        <button
          type="button"
          class="min-h-9 rounded-lg bg-[#FF7A3D] px-3.5 text-[12.5px] font-semibold text-[#1A0F08]"
          onclick={submit}
        >Send all answers</button>
      </div>
    {:else if current}
      <div class="font-mono text-[10px] tracking-[0.08em] text-[#FFB37A] uppercase">
        Question {step + 1} of {questions.length}
      </div>
      <h3 class="mt-1 font-display text-[15px] leading-snug font-semibold text-fg-1">{current.question}</h3>
      {#if current.helper}
        <p class="mt-1 text-[12px] leading-5 text-fg-3">{current.helper}</p>
      {/if}

      <div class="mt-2.5 space-y-1.5">
        {#each current.options ?? [] as option, index (index)}
          {@const selected = currentAnswer.choice === index}
          <button
            type="button"
            class="flex w-full min-w-0 items-start gap-2 rounded-xl border px-2.5 py-2 text-left transition-colors {selected
              ? 'border-[#FF7A3D]/60 bg-[#1A1512]'
              : 'border-white/[0.08] bg-[#0D0F16] hover:border-white/[0.16]'}"
            aria-pressed={selected}
            onclick={() => choose(index)}
          >
            <span
              class="mt-0.5 flex size-5 shrink-0 items-center justify-center rounded-md font-mono text-[10px] font-semibold {selected
                ? 'bg-[#FF7A3D] text-[#1A0F08]'
                : 'bg-white/[0.07] text-fg-2'}"
            >{optionLetter(index)}</span>
            <span class="min-w-0 flex-1">
              <span class="flex min-w-0 flex-wrap items-center gap-1.5">
                <span class="text-[13px] font-medium text-fg-1">{option.label}</span>
                {#if option.recommended}
                  <span class="inline-flex items-center gap-1 rounded-full bg-[#FF7A3D]/15 px-1.5 py-0.5 font-mono text-[9px] font-medium text-[#FFB37A]">
                    ✦ Recommended
                  </span>
                {/if}
              </span>
              {#if option.detail}
                <span class="mt-0.5 block text-[12px] leading-[1.45] text-fg-3">{option.detail}</span>
              {/if}
            </span>
            <span
              class="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border {selected
                ? 'border-[#FF7A3D] bg-[#FF7A3D] text-[9px] text-[#1A0F08]'
                : 'border-white/[0.22]'}"
            >{selected ? '✓' : ''}</span>
          </button>
        {/each}
      </div>

      <div class="mt-2.5 flex min-w-0 items-center gap-2 rounded-xl border border-white/[0.10] bg-[#0D0F16] px-2.5 py-1.5 focus-within:border-[#FF7A3D]/60">
        <span class="shrink-0 text-[12px] text-fg-3" aria-hidden="true">✎</span>
        <input
          type="text"
          class="min-w-0 flex-1 bg-transparent py-1 text-[13px] text-fg-1 outline-none placeholder:text-fg-4"
          placeholder="Type your own answer…"
          aria-label="Custom answer"
          value={currentAnswer.choice === null ? currentAnswer.text : ''}
          oninput={(event) => typeAnswer(event.currentTarget.value)}
        />
        <span class="shrink-0 font-mono text-[9px] text-fg-4">CUSTOM</span>
      </div>

      <div class="mt-2.5 flex items-center gap-2">
        {#if step > 0}
          <button type="button" class="min-h-9 rounded-lg px-2 text-[12px] text-fg-3 hover:text-fg-1" onclick={back}>Back</button>
        {/if}
        <button type="button" class="min-h-9 rounded-lg px-2.5 text-[12px] text-fg-3 hover:text-fg-1" onclick={skip}>Skip</button>
        <span class="min-w-0 flex-1"></span>
        <button
          type="button"
          class="min-h-9 rounded-lg px-3.5 text-[12.5px] font-semibold {canSend
            ? 'bg-[#FF7A3D] text-[#1A0F08]'
            : 'cursor-not-allowed bg-white/[0.07] text-fg-4'}"
          disabled={!canSend}
          onclick={send}
        >{canSend ? (currentAnswer.choice !== null ? `Send ${optionLetter(currentAnswer.choice)}` : 'Send answer') : 'Send'}</button>
      </div>
    {/if}
  </div>
</div>
