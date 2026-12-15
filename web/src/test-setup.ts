
class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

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

Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

Element.prototype.animate ??= function () {
  const animation = { playState: 'running', currentTime: 0, effect: null, onfinish: null as null | (() => void), cancel() {} };
  queueMicrotask(() => animation.onfinish?.());
  return animation as unknown as Animation;
};

const popoverStyle = document.createElement('style');
popoverStyle.textContent = '[popover] { display: block !important; }';
document.head.append(popoverStyle);
