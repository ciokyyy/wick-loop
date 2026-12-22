import { cleanup } from '@testing-library/svelte';
import { afterAll, afterEach, beforeEach, vi } from 'vitest';

class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const originalResizeObserver = globalThis.ResizeObserver;
const originalPointerEvent = globalThis.PointerEvent;
const originalInnerWidth = window.innerWidth;
const originalInnerHeight = window.innerHeight;
const originalVisibilityState = Object.getOwnPropertyDescriptor(document, 'visibilityState');
const originalSetPointerCapture = Object.getOwnPropertyDescriptor(Element.prototype, 'setPointerCapture');

globalThis.ResizeObserver ??= ResizeObserverStub as unknown as typeof ResizeObserver;

class PointerEventStub extends MouseEvent {
  pointerId: number;
  pointerType: string;
  isPrimary: boolean;
  constructor(type: string, init: PointerEventInit = {}) {
    super(type, init as MouseEventInit);
    this.pointerId = init.pointerId ?? 0;
    this.pointerType = init.pointerType ?? 'mouse';
    this.isPrimary = init.isPrimary ?? true;
  }
}
globalThis.PointerEvent ??= PointerEventStub as unknown as typeof PointerEvent;

const VIEWPORT = { width: 800, height: 600 };
const VIRTUAL_VIEWPORTS = new Set(['feed-scroller', 'model-viewport']);

Object.defineProperty(HTMLElement.prototype, 'clientHeight', {
  configurable: true,
  get(this: HTMLElement) {
    return VIRTUAL_VIEWPORTS.has(this.dataset.testid ?? '') ? VIEWPORT.height : 0;
  }
});

Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
  configurable: true,
  get(this: HTMLElement) {
    return VIRTUAL_VIEWPORTS.has(this.dataset.testid ?? '') ? VIEWPORT.width : 0;
  }
});

HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
  const on = VIRTUAL_VIEWPORTS.has(this.dataset.testid ?? '');
  const height = on ? VIEWPORT.height : 0;
  const width = on ? VIEWPORT.width : 0;
  return { x: 0, y: 0, top: 0, left: 0, right: width, bottom: height, width, height, toJSON: () => ({}) };
};

const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
Range.prototype.getClientRects = () => ({ 0: emptyRect, length: 1, item: () => emptyRect, [Symbol.iterator]: () => [emptyRect][Symbol.iterator]() }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => emptyRect;
Object.defineProperty(document, 'elementFromPoint', { configurable: true, writable: true, value: () => document.body });

Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

type StubAnimation = {
  playState: string;
  currentTime: number;
  effect: null;
  onfinish: null | (() => void);
  oncancel: null | (() => void);
  finished: Promise<Animation>;
  keyframes: Keyframe[] | PropertyIndexedKeyframes | null;
  options: number | KeyframeAnimationOptions | undefined;
  readonly cancelled: boolean;
  cancel(): void;
};

type AnimateCall = {
  target: Element;
  keyframes: Keyframe[] | PropertyIndexedKeyframes | null;
  options: number | KeyframeAnimationOptions | undefined;
  animation: StubAnimation;
};

const animateCalls: AnimateCall[] = [];

function animateStub(this: Element, keyframes: Keyframe[] | PropertyIndexedKeyframes | null, options?: number | KeyframeAnimationOptions) {
  let resolveFinished: (value: Animation) => void = () => {};
  let rejectFinished: (reason?: unknown) => void = () => {};
  const finished = new Promise<Animation>((resolve, reject) => {
    resolveFinished = resolve;
    rejectFinished = reject;
  });
  finished.catch(() => {});
  let cancelled = false;
  let completed = false;
  const animation: StubAnimation = {
    playState: 'running',
    currentTime: 0,
    effect: null,
    onfinish: null as null | (() => void),
    oncancel: null as null | (() => void),
    finished,
    keyframes,
    options,
    get cancelled() {
      return cancelled;
    },
    cancel() {
      if (cancelled) return;
      cancelled = true;
      animation.playState = 'idle';
      if (!completed) {
        rejectFinished(new DOMException('The animation was aborted.', 'AbortError'));
        animation.oncancel?.();
      }
    }
  };
  animateCalls.push({ target: this, keyframes, options, animation });
  queueMicrotask(() => {
    if (cancelled) return;
    completed = true;
    animation.playState = 'finished';
    resolveFinished(animation as unknown as Animation);
    animation.onfinish?.();
  });
  return animation as unknown as Animation;
}
Object.assign(animateStub, { calls: animateCalls });
beforeEach(() => {
  Element.prototype.animate = animateStub as unknown as typeof Element.prototype.animate;
});

const popoverStyle = document.createElement('style');
popoverStyle.textContent = '[popover] { display: block !important; }';
document.head.append(popoverStyle);

function restoreProperty(target: object, name: string, value: unknown) {
  const descriptor = Object.getOwnPropertyDescriptor(target, name);
  if (descriptor?.configurable === false) {
    if (descriptor.writable) (target as Record<string, unknown>)[name] = value;
    return;
  }
  Object.defineProperty(target, name, { value, configurable: true, writable: true, enumerable: descriptor?.enumerable ?? true });
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  vi.useRealTimers();
  if (typeof localStorage !== 'undefined') localStorage.clear();
  if (typeof sessionStorage !== 'undefined') sessionStorage.clear();
  document.body.innerHTML = '';
  animateCalls.length = 0;
  restoreProperty(globalThis, 'ResizeObserver', originalResizeObserver ?? ResizeObserverStub);
  restoreProperty(globalThis, 'PointerEvent', originalPointerEvent ?? PointerEventStub);
  restoreProperty(window, 'innerWidth', originalInnerWidth);
  restoreProperty(window, 'innerHeight', originalInnerHeight);
  if (originalVisibilityState) Object.defineProperty(document, 'visibilityState', originalVisibilityState);
  else Reflect.deleteProperty(document, 'visibilityState');
  if (originalSetPointerCapture) Object.defineProperty(Element.prototype, 'setPointerCapture', originalSetPointerCapture);
  else Reflect.deleteProperty(Element.prototype, 'setPointerCapture');
});

afterAll(() => {
  for (const style of document.head.querySelectorAll('style')) {
    if (style !== popoverStyle) style.remove();
  }
  vi.resetModules();
});
