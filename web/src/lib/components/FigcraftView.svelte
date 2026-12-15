<script lang="ts">
  import { onMount } from 'svelte';
  import FigcraftAgentHud from './FigcraftAgentHud.svelte';
  import { downloadFigcraftFile, startFigcraft } from '../figcraft-web';
  import { api } from '../api';
  import type { Project, Session } from '../api/types';
  import { popPanel } from '$lib/motion';

  let { project, sessions, currentSessionId = null, onbacktofeed }: {
    project: Project;
    sessions: Session[];
    currentSessionId?: string | null;
    onbacktofeed?: (sessionId: string) => void;
  } = $props();
  let error = $state('');
  let canvas: HTMLCanvasElement;

  function start() {
    error = '';
    void startFigcraft(project.id).catch((cause) => { error = String(cause); });
  }

  onMount(() => {
    const failed = () => { error = 'FigCraft could not start. Check WebGPU or WebGL2 support.'; };
    canvas.addEventListener('figcraft:save', downloadFigcraftFile);
    canvas.addEventListener('figcraft:failed', failed);
    start();
    return () => {
      canvas.removeEventListener('figcraft:save', downloadFigcraftFile);
      canvas.removeEventListener('figcraft:failed', failed);
    };
  });
</script>

<div class="relative min-h-0 w-full flex-1 overflow-hidden bg-surface-0">
  <canvas bind:this={canvas} id="figcraft_canvas" data-host="page" class="absolute inset-0 block h-full w-full touch-none" aria-label="FigCraft design editor"></canvas>
  <div id="figcraft_loading" class="pointer-events-none absolute inset-0 flex items-center justify-center bg-surface-0/70 p-4 backdrop-blur-sm">
    <div class="flex items-center gap-2.5 rounded-full border border-border/80 bg-surface-1/85 px-4 py-2 text-[12px] text-fg-3 shadow-popover">
      <span class="size-3.5 animate-spin rounded-full border-2 border-border-strong border-t-fg-2" aria-hidden="true"></span>
      Loading FigCraft…
    </div>
  </div>
  {#if error}
    <div role="alert" class="absolute inset-0 flex items-center justify-center bg-surface-0/85 p-6 backdrop-blur-sm" in:popPanel>
      <div class="w-full max-w-sm rounded-xl border border-border/80 bg-surface-1/90 p-4 shadow-popover">
        <p class="text-[13px] font-medium text-fg-1">FigCraft could not start</p>
        <p class="mt-1.5 text-[12px] text-fg-3">{error}</p>
        <button type="button" class="btn btn-outline ui-press mt-3" onclick={start}>Reload FigCraft</button>
      </div>
    </div>
  {/if}
  <FigcraftAgentHud
    {project}
    {sessions}
    {currentSessionId}
    onsendprompt={async (sessionId, text) => { await api.prompt(sessionId, text, []); }}
    {onbacktofeed}
  />
</div>
