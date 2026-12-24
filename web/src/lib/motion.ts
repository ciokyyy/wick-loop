import { Spring, Tween } from 'svelte/motion';
import { fade, slide as slideHeight, type TransitionConfig } from 'svelte/transition';

export { flip } from 'svelte/animate';

type Step = 'instant' | 'fast' | 'exit' | 'standard' | 'emphasis' | 'enter';
type SlideOptions = { axis?: 'x' | 'y'; amount?: number; step?: Step; delay?: number; skip?: boolean };
type SpringPreset = 'snappy' | 'gentle' | 'tactile';
type SpringConfig = { stiffness: number; damping: number; precision: number };
type TweenConfig = { duration?: number; delay?: number; easing?: (t: number) => number };

export const SPRING_SNAPPY: SpringConfig = { stiffness: 0.18, damping: 0.72, precision: 0.004 };
export const SPRING_GENTLE: SpringConfig = { stiffness: 0.11, damping: 0.76, precision: 0.004 };
export const SPRING_TACTILE: SpringConfig = { stiffness: 0.24, damping: 0.62, precision: 0.004 };
export const SPRING_REDUCED: SpringConfig = { stiffness: 1, damping: 1, precision: 0.001 };

const DURATION_TOKENS: Record<Step, readonly string[]> = {
  instant: ['--dur-micro', '--dur-instant'],
  fast: ['--dur-fast'],
  exit: ['--dur-exit', '--dur-fast'],
  standard: ['--dur-base', '--dur-standard'],
  emphasis: ['--dur-emphasis'],
  enter: ['--dur-enter']
};

const bezier = (p1: number, p2: number, t: number) => {
  const u = 1 - t;
  return 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t;
};

function cubicBezier(value: string): (t: number) => number {
  const numbers = value.match(/-?\d*\.?\d+/g)?.map(Number) ?? [];
  if (numbers.length !== 4) return (t) => t;
  const [x1, y1, x2, y2] = numbers;
  return (t) => {
    if (t <= 0 || t >= 1) return t;
    let low = 0;
    let high = 1;
    for (let i = 0; i < 16; i += 1) {
      const mid = (low + high) / 2;
      if (bezier(x1, x2, mid) < t) low = mid;
      else high = mid;
    }
    return bezier(y1, y2, (low + high) / 2);
  };
}

export function isReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  return Boolean(window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}

const prefersReducedMotion = isReducedMotion;

const token = (name: string) =>
  typeof document === 'undefined' ? '' : getComputedStyle(document.documentElement).getPropertyValue(name);

const expoOut = () => cubicBezier(token('--ease-out-expo') || '0.22, 1, 0.36, 1');

function durationMs(value: string) {
  const n = Number.parseFloat(value);
  if (!Number.isFinite(n)) return 0;
  const unit = value.trim();
  return unit.endsWith('ms') ? n : unit.endsWith('s') ? n * 1000 : n;
}

const readDuration = (step: Step) => {
  const names = DURATION_TOKENS[step];
  const raw = names.map(token).find((value) => value.trim().length > 0) ?? '';
  return durationMs(raw);
};

export function motionParams(step: Step = 'standard') {
  const ms = readDuration(step);
  const duration = prefersReducedMotion() || !(ms > 0) ? 0 : ms;
  const curve = token(step === 'exit' ? '--ease-exit' : '--ease-out-expo') || token('--ease-smooth');
  return { duration, easing: cubicBezier(curve) };
}

export function slide(_node: Element | null, options: SlideOptions = {}): TransitionConfig {
  const { axis = 'y', amount = 8, step = 'enter', delay = 0 } = options;
  const { duration, easing } = motionParams(step);
  return {
    duration,
    delay,
    easing,
    css: (t) => {
      const travel = (1 - t) * amount;
      return `opacity: ${t}; transform: ${axis === 'x' ? `translateX(${travel}px)` : `translateY(${travel}px)`};`;
    }
  };
}

const travel = (node: Element | null, { skip = false, ...options }: SlideOptions = {}) =>
  skip ? ({ duration: 0 } as TransitionConfig) : slide(node, options);

export const rise = (node: Element | null, options?: SlideOptions) => travel(node, { amount: 8, ...options });
export const slideUp = (node: Element | null, options?: SlideOptions) => travel(node, { amount: 10, ...options });
export const slideDown = (node: Element | null, options?: SlideOptions) => travel(node, { amount: -8, ...options });

export function fadeAt(node: Element, options?: { step?: Step; skip?: boolean }): TransitionConfig {
  if (options?.skip) return { duration: 0 };
  return fade(node, motionParams(options?.step ?? 'standard'));
}

export function collapse(node: Element, options?: { step?: Step }) {
  return slideHeight(node, motionParams(options?.step ?? 'enter'));
}

export function intentSwap(_node: Element | null): TransitionConfig {
  if (prefersReducedMotion()) return { duration: 0 };
  return {
    duration: 220,
    easing: expoOut(),
    css: (t) => `opacity:${t};transform:translateY(${(1 - t) * 6}px);`
  };
}

const blurredArrival =
  (distance: number, duration: number, scaleFrom = 1) =>
  (_node: Element | null, options: SlideOptions = {}): TransitionConfig => {
    if (options.skip || prefersReducedMotion()) return { duration: 0 };
    return {
      duration,
      delay: options.delay ?? 0,
      easing: expoOut(),
      css: (t) => {
        const scale = scaleFrom === 1 ? '' : ` scale(${(scaleFrom + (1 - scaleFrom) * t).toFixed(3)})`;
        return `opacity:${t};transform:translateY(${((1 - t) * distance).toFixed(2)}px)${scale};`;
      }
    };
  };

export const arrive = blurredArrival(6, 240);
export const launch = blurredArrival(10, 260, 0.97);

export function openuiReveal(
  _node: Element | null,
  options: { skip?: boolean; delay?: number } = {},
): TransitionConfig {
  if (options.skip || prefersReducedMotion()) return { duration: 0 };
  const { duration, easing } = motionParams('enter');
  return {
    duration,
    delay: options.delay ?? 0,
    easing,
    css: (t) =>
      `opacity:${t};transform:translateY(${((1 - t) * 8).toFixed(2)}px);`
  };
}

export function flipAnimation() {
  const { duration, easing } = motionParams('standard');
  return duration ? { duration, easing } : { duration: 0 };
}

export const rowEnter: SlideOptions = { amount: 8, step: 'standard' };

export function flipReady(node: Element) {
  if (typeof node.getAnimations !== 'function') node.getAnimations = () => [];
}

export function readTranslateX(el: HTMLElement): number {
  const transform = getComputedStyle(el).transform;
  if (!transform || transform === 'none' || typeof DOMMatrix === 'undefined') return 0;
  try {
    return new DOMMatrix(transform).m41;
  } catch {
    return 0;
  }
}

type DrawerPushTarget = { el: HTMLElement; fromX: number; toX: number };
type DrawerPushOptions = { durationMs: number; easing: string; onSettle: () => void };

export function animateDrawerPush(targets: DrawerPushTarget[], opts: DrawerPushOptions): () => void {
  const reset = () => {
    for (const { el } of targets) {
      el.style.willChange = '';
      el.style.transform = '';
    }
  };
  const canAnimate = targets.length > 0 && targets.every(({ el }) => typeof el.animate === 'function');
  if (isReducedMotion() || opts.durationMs <= 0 || !canAnimate) {
    reset();
    opts.onSettle();
    return () => {};
  }
  const animations = targets.map(({ el, fromX, toX }) => {
    el.style.willChange = 'transform';
    return el.animate(
      [{ transform: `translateX(${fromX}px)` }, { transform: `translateX(${toX}px)` }],
      { duration: opts.durationMs, easing: opts.easing, fill: 'both' }
    );
  });
  let settled = false;
  const stop = () => {
    for (const animation of animations) animation.cancel();
    reset();
  };
  const finish = () => {
    if (settled) return;
    settled = true;
    stop();
    opts.onSettle();
  };
  const cancel = () => {
    if (settled) return;
    settled = true;
    stop();
  };
  animations[0].onfinish = finish;
  return cancel;
}

export function cssTiming(step: Step, fallbackMs: number, easingToken = '', fallbackEasing = 'linear') {
  const ms = readDuration(step);
  const easing = (easingToken ? token(easingToken).trim() : '') || fallbackEasing;
  return { durationMs: ms > 0 ? ms : fallbackMs, easing };
}
const SPRING_PRESETS: Record<SpringPreset, SpringConfig> = {
  snappy: SPRING_SNAPPY,
  gentle: SPRING_GENTLE,
  tactile: SPRING_TACTILE
};

export function springConfig(preset: SpringPreset = 'snappy'): SpringConfig {
  if (isReducedMotion()) return SPRING_REDUCED;
  return SPRING_PRESETS[preset];
}

export function createSpring(initial: number, preset: SpringPreset = 'snappy'): Spring<number> {
  const spring = new Spring<number>(initial, springConfig(preset));
  if (isReducedMotion()) {
    const set = spring.set.bind(spring);
    spring.set = (value, options) => set(value, { ...options, instant: true });
  }
  return spring;
}

export function createTween(initial: number, options: TweenConfig = {}): Tween<number> {
  const reduced = prefersReducedMotion();
  const tween = new Tween<number>(initial, {
    duration: reduced ? 0 : (options.duration ?? motionParams('standard').duration),
    delay: reduced ? 0 : (options.delay ?? 0),
    easing: options.easing ?? expoOut()
  });
  if (reduced) {
    const set = tween.set.bind(tween);
    tween.set = (value, next) => set(value, { ...next, duration: 0, delay: 0 });
  }
  return tween;
}

export function staggerDelay(index: number, stepMs = 24, maxMs = 180): number {
  if (isReducedMotion()) return 0;
  return Math.min(maxMs, Math.max(0, index) * stepMs);
}

type OverlayOptions = { step?: Step; skip?: boolean };

export function popPanel(_node: Element | null, options: OverlayOptions = {}): TransitionConfig {
  if (options.skip) return { duration: 0 };
  if (isReducedMotion()) return { duration: 0, css: (t) => `opacity: ${t};` };
  const { duration, easing } = motionParams(options.step ?? 'fast');
  return {
    duration,
    easing,
    css: (t) => `opacity: ${t}; transform: translateY(${((1 - t) * -4).toFixed(2)}px) scale(${(0.97 + 0.03 * t).toFixed(3)});`,
  };
}

type ViewSwapOptions = OverlayOptions & { axis?: 'x' | 'y'; direction?: 1 | -1 };

export function viewSwap(_node: Element | null, options: ViewSwapOptions = {}): TransitionConfig {
  if (options.skip) return { duration: 0 };
  if (isReducedMotion()) return { duration: 0, css: (t) => `opacity: ${t};` };
  const { duration, easing } = motionParams(options.step ?? 'standard');
  const axis = options.axis ?? 'y';
  const direction = options.direction ?? 1;
  return {
    duration,
    easing,
    css: (t) =>
      `opacity: ${t}; transform: translate${axis === 'x' ? 'X' : 'Y'}(${((1 - t) * (axis === 'x' ? direction * 14 : 6)).toFixed(2)}px);`,
  };
}

export function blockOutgoingLayer(event: Event) {
  const el = event.currentTarget as HTMLElement;
  el.inert = true;
  el.style.pointerEvents = 'none';
}

export function restoreIncomingLayer(event: Event) {
  const el = event.currentTarget as HTMLElement;
  el.inert = false;
  el.style.pointerEvents = '';
}

export function sheetSlide(
  _node: Element | null,
  options: { side?: 'bottom' | 'right'; step?: Step; skip?: boolean } = {},
): TransitionConfig {
  if (options.skip) return { duration: 0 };
  if (isReducedMotion()) return { duration: 0, css: (t) => `opacity: ${t};` };
  const { duration, easing } = motionParams(options.step ?? 'enter');
  return {
    duration,
    easing,
    css: (t) => {
      const pct = ((1 - t) * 100).toFixed(2);
      const transform = t >= 1 ? 'none' : options.side === 'right' ? `translateX(${pct}%)` : `translateY(${pct}%)`;
      return `opacity: ${t}; transform: ${transform};`;
    }
  };
}

export const MOTION_CLASS = {
  press: 'ui-press',
  popup: 'ui-popup',
  backdrop: 'ui-backdrop',
  drawerBottom: 'ui-drawer-bottom',
  drawerRight: 'ui-drawer-right',
  radarCore: 'radar-core',
  radarRing: 'radar-ring',
  beam: 'composer-beam',
  shimmer: 'live-shimmer',
  streamBeam: 'stream-beam',
} as const;
