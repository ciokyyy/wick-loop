<script lang="ts">
  import { bakeSize, circleFromDrag, drawMarks, type Mark, type Point } from '$lib/issues';

  type Props = {
    file: File;
    onbake: (result: { name: string; bytes: Blob; original?: { name: string; file: File } }) => void;
    oncancel: () => void;
  };
  let { file, onbake, oncancel }: Props = $props();

  let tool = $state<'circle' | 'arrow' | 'free'>('circle');
  let marks = $state<Mark[]>([]);
  let draft = $state<Mark | null>(null);
  let drag = $state<{ start: Point; points: Point[] } | null>(null);
  let natural = $state({ w: 0, h: 0 });
  let img = $state<HTMLImageElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let src = $state('');
  let message = $state('');
  let error = $state('');
  let busy = $state(false);

  const MIN_DRAG = 3;
  const stroke = '#f97316';

  $effect(() => {
    const url = URL.createObjectURL(file);
    src = url;
    return () => URL.revokeObjectURL(url);
  });

  $effect(() => {
    void file;
    marks = [];
    draft = null;
    drag = null;
    natural = { w: 0, h: 0 };
    message = '';
    error = '';
    busy = false;
  });

  $effect(() => {
    void marks;
    void draft;
    void natural;
    void canvas;
    draw();
  });

  function draw() {
    const el = canvas;
    if (!el) return;
    if (natural.w && (el.width !== natural.w || el.height !== natural.h)) {
      el.width = natural.w;
      el.height = natural.h;
    }
    const ctx = el.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, el.width, el.height);
    if (img) ctx.drawImage(img, 0, 0);
    ctx.strokeStyle = stroke;
    ctx.lineWidth = Math.max(2, Math.round(el.width / 400));
    drawMarks(ctx, draft ? [...marks, draft] : marks);
  }

  function onImageLoad() {
    if (!img) return;
    natural = { w: img.naturalWidth, h: img.naturalHeight };
  }

  function toImage(event: { clientX: number; clientY: number }): Point {
    const el = canvas!;
    const rect = el.getBoundingClientRect();
    const kx = rect.width ? el.width / rect.width : 1;
    const ky = rect.height ? el.height / rect.height : 1;
    return { x: (event.clientX - rect.left) * kx, y: (event.clientY - rect.top) * ky };
  }

  function markFor(start: Point, current: Point, points: Point[]): Mark {
    if (tool === 'circle') return circleFromDrag(start, current);
    if (tool === 'arrow') return { kind: 'arrow', from: start, to: current };
    return { kind: 'free', points: [...points] };
  }

  function onPointerDown(event: PointerEvent) {
    if (!natural.w) return;
    const el = event.currentTarget as HTMLCanvasElement | null;
    if (el && typeof event.pointerId === 'number') el.setPointerCapture?.(event.pointerId);
    const point = toImage(event);
    drag = { start: point, points: [point] };
    draft = markFor(point, point, [point]);
  }

  function onPointerMove(event: { clientX: number; clientY: number }) {
    if (!drag) return;
    const point = toImage(event);
    const points = tool === 'free' ? [...drag.points, point] : drag.points;
    drag = { start: drag.start, points };
    draft = markFor(drag.start, point, points);
  }

  function onPointerUp(event: PointerEvent) {
    if (!drag) return;
    const point = toImage(event);
    const moved = [point, ...drag.points].some(
      (p) => Math.hypot(p.x - drag!.start.x, p.y - drag!.start.y) >= MIN_DRAG
    );
    if (moved) {
      const points = tool === 'free' ? [...drag.points, point] : drag.points;
      marks = [...marks, markFor(drag.start, point, points)];
    }
    drag = null;
    draft = null;
  }

  function onPointerCancel() {
    drag = null;
    draft = null;
  }

  function undo() {
    marks = marks.slice(0, -1);
  }

  function clear() {
    marks = [];
  }

  function canvasBlob(el: HTMLCanvasElement): Promise<Blob> {
    return new Promise((resolve, reject) => {
      el.toBlob((blob) => {
        if (blob) resolve(blob);
        else reject(new Error('Canvas export failed.'));
      }, 'image/png');
    });
  }

  function pngName(name: string) {
    return `${name.replace(/\.[^./\\]+$/, '')}.png`;
  }

  async function attach() {
    if (busy) return;
    error = '';
    message = '';
    if (marks.length === 0) {
      onbake({ name: file.name, bytes: file });
      return;
    }
    const source = img;
    if (!source || !natural.w) {
      error = 'Image is not ready yet.';
      return;
    }
    busy = true;
    try {
      const baseW = natural.w;
      const baseH = natural.h;
      const { blob, scale } = await bakeSize(async (factor) => {
        const out = document.createElement('canvas');
        out.width = Math.max(1, Math.round(baseW * factor));
        out.height = Math.max(1, Math.round(baseH * factor));
        const ctx = out.getContext('2d');
        if (!ctx) throw new Error('Canvas is not available.');
        ctx.scale(factor, factor);
        ctx.drawImage(source, 0, 0);
        ctx.strokeStyle = stroke;
        ctx.lineWidth = Math.max(2, Math.round(baseW / 400));
        drawMarks(ctx, marks);
        return canvasBlob(out);
      });
      if (scale < 1) {
        const w = Math.round(baseW * scale);
        const h = Math.round(baseH * scale);
        message = `Downscaled to ${w}×${h} (${(blob.size / (1024 * 1024)).toFixed(1)} MB).`;
      }
      onbake({ name: pngName(file.name), bytes: blob, original: { name: file.name, file } });
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = false;
    }
  }

  const toolButton = 'ui-press inline-flex min-h-8 items-center rounded-lg border border-white/[0.08] bg-[#10131C] px-2.5 text-[11.5px] font-medium text-[#B5BBD0] transition-colors hover:border-white/[0.14] hover:text-fg-1 disabled:opacity-40 max-sm:min-h-11';
  const toolSelected = 'border-[#FF7A3D]/40 bg-[#FF7A3D]/15 text-[#FFB37A]';
</script>

<div class="flex flex-col gap-3 text-[12.5px] text-fg-1">
  <div class="flex flex-wrap items-center gap-1.5">
    <button
      type="button"
      class="{toolButton} {tool === 'circle' ? toolSelected : ''}"
      aria-pressed={tool === 'circle'}
      onclick={() => (tool = 'circle')}>Circle</button>
    <button
      type="button"
      class="{toolButton} {tool === 'arrow' ? toolSelected : ''}"
      aria-pressed={tool === 'arrow'}
      onclick={() => (tool = 'arrow')}>Arrow</button>
    <button
      type="button"
      class="{toolButton} {tool === 'free' ? toolSelected : ''}"
      aria-pressed={tool === 'free'}
      onclick={() => (tool = 'free')}>Freehand</button>
    <button type="button" class={toolButton} disabled={!marks.length} onclick={undo}>Undo</button>
    <button type="button" class={toolButton} disabled={!marks.length} onclick={clear}>Clear</button>
    <span class="ml-auto"></span>
    <button
      type="button"
      class="ui-press inline-flex min-h-8 items-center rounded-lg bg-[#FF7A3D] px-3 font-display text-[11.5px] font-semibold text-[#090A0F] transition-colors hover:bg-[#FF8F58] disabled:opacity-50 max-sm:min-h-11"
      disabled={busy}
      onclick={attach}>Attach</button>
    <button type="button" class={toolButton} onclick={oncancel}>Cancel</button>
  </div>
  {#if message}
    <p role="status" class="rounded-xl border border-white/[0.08] bg-[#0B0D14] px-3 py-2 text-[11.5px] text-fg-2">{message}</p>
  {/if}
  {#if error}
    <p role="alert" class="rounded-xl border border-status-failed/30 bg-status-failed/10 px-3 py-2 text-[11.5px] text-failed-fg">{error}</p>
  {/if}
  <div class="relative inline-block max-w-full overflow-hidden rounded-xl border border-white/[0.08] bg-[#0B0D14]">
    <img bind:this={img} {src} alt={file.name} onload={onImageLoad} class="block h-auto w-full max-w-full" />
    <canvas
      bind:this={canvas}
      aria-label="Image marks"
      class="absolute inset-0 h-full w-full cursor-crosshair touch-none"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerCancel}
    ></canvas>
  </div>
</div>
