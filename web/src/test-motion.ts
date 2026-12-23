import { vi } from 'vitest';

export type HeldAnimation = {
  target: Element;
  keyframes: Keyframe[];
  options: KeyframeAnimationOptions;
  finish: () => void;
  cancelled: () => boolean;
};

const DURATIONS: Record<string, string> = {
  '--dur-fast': '180ms',
  '--dur-exit': '170ms',
  '--dur-micro': '120ms',
  '--dur-instant': '120ms',
  '--dur-base': '240ms',
  '--dur-standard': '240ms',
  '--dur-emphasis': '340ms',
  '--dur-enter': '280ms'
};

export function holdAnimations() {
  const realComputed = window.getComputedStyle.bind(window);
  vi.spyOn(window, 'getComputedStyle').mockImplementation(((el: Element, pseudo?: string | null) => {
    const style = realComputed(el, pseudo ?? undefined);
    if (el !== document.documentElement) return style;
    return new Proxy(style, {
      get(target, prop) {
        if (prop === 'getPropertyValue') {
          return (name: string) => DURATIONS[name] ?? target.getPropertyValue(name);
        }
        const value = Reflect.get(target, prop, target);
        return typeof value === 'function' ? value.bind(target) : value;
      }
    });
  }) as typeof window.getComputedStyle);
  const held: HeldAnimation[] = [];
  vi.spyOn(Element.prototype, 'animate').mockImplementation(function (
    this: Element,
    keyframes: Keyframe[] | PropertyIndexedKeyframes | null,
    options?: number | KeyframeAnimationOptions
  ) {
    let finished = false;
    let cancelled = false;
    let onfinish: (() => void) | null = null;
    let oncancel: (() => void) | null = null;
    const opts = (typeof options === 'number' ? { duration: options } : options ?? {}) as KeyframeAnimationOptions;
    const frames = (Array.isArray(keyframes) ? keyframes : keyframes ? [keyframes] : []) as Keyframe[];
    const record: HeldAnimation = {
      target: this,
      keyframes: frames,
      options: opts,
      finish() {
        if (finished || cancelled) return;
        finished = true;
        animation.currentTime = opts.duration ?? 0;
        animation.playState = 'finished';
        onfinish?.();
      },
      cancelled: () => cancelled
    };
    const animation: Record<string, unknown> = {
      playState: 'running',
      currentTime: 0,
      get onfinish() { return onfinish; },
      set onfinish(fn) { onfinish = fn; },
      get oncancel() { return oncancel; },
      set oncancel(fn) { oncancel = fn; },
      cancel() {
        if (cancelled) return;
        cancelled = true;
        animation.playState = 'idle';
        oncancel?.();
      }
    };
    if (Number(opts.duration) > 0) held.push(record);
    else queueMicrotask(() => record.finish());
    return animation as unknown as Animation;
  });
  return held;
}

export function finishHeld(held: HeldAnimation[]) {
  for (let i = 0; i < held.length; i += 1) held[i].finish();
}
