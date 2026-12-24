type OverlayEntry = {
  close: () => void;
  root?: () => Element | null | undefined;
  trigger?: () => Element | null | undefined;
};

const stack: OverlayEntry[] = [];
let listening = false;

function remove(entry: OverlayEntry) {
  const index = stack.indexOf(entry);
  if (index >= 0) stack.splice(index, 1);
}

function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return;
  const entry = stack[stack.length - 1];
  if (!entry) return;
  event.preventDefault();
  entry.close();
}

function onPointerdown(event: PointerEvent) {
  const entry = stack[stack.length - 1];
  if (!entry?.root) return;
  const target = event.target;
  if (!(target instanceof Element)) return;
  const trigger = entry.trigger?.();
  if (trigger && trigger.contains(target)) return;
  const root = entry.root();
  if (root && !root.contains(target)) entry.close();
}

function listen() {
  if (listening || typeof window === 'undefined') return;
  listening = true;
  window.addEventListener('keydown', onKeydown, true);
  window.addEventListener('pointerdown', onPointerdown, true);
}

export function pushOverlay(
  close: () => void,
  opts?: { nested?: boolean; root?: () => Element | null | undefined; trigger?: () => Element | null | undefined }
) {
  listen();
  if (!opts?.nested) {
    for (const entry of [...stack].reverse()) {
      remove(entry);
      entry.close();
    }
  }
  const entry: OverlayEntry = { close, root: opts?.root, trigger: opts?.trigger };
  stack.push(entry);
  let done = false;
  return () => {
    if (done) return;
    done = true;
    remove(entry);
  };
}
