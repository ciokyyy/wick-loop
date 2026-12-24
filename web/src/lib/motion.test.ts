import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  animateDrawerPush, arrive, collapse, createSpring, createTween, cssTiming, fadeAt, flip, flipAnimation, flipReady,
  intentSwap, isReducedMotion, launch, MOTION_CLASS, motionParams, openuiReveal, popPanel, readTranslateX, rise,
  rowEnter, sheetSlide, slide, slideDown, slideUp, springConfig, SPRING_GENTLE, SPRING_REDUCED, SPRING_SNAPPY,
  SPRING_TACTILE, staggerDelay, viewSwap
} from './motion';

const root = document.documentElement.style;
const tokens = ['--dur-micro', '--dur-fast', '--dur-instant', '--dur-base', '--dur-standard', '--dur-emphasis', '--dur-enter', '--dur-exit', '--ease-smooth', '--ease-out-expo', '--ease-exit'];
const setTokens = () => {
  root.setProperty('--dur-micro', '120ms');
  root.setProperty('--dur-fast', '180ms');
  root.setProperty('--dur-base', '240ms');
  root.setProperty('--dur-emphasis', '340ms');
  root.setProperty('--dur-enter', '280ms');
  root.setProperty('--dur-exit', '170ms');
  root.setProperty('--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)');
  root.setProperty('--ease-exit', '0.7, 0, 0.84, 0');
  root.setProperty('--ease-smooth', 'cubic-bezier(0.22, 1, 0.36, 1)');
};
const reducedMotion = () =>
  vi.stubGlobal('matchMedia', (query: string) => ({ matches: query.includes('prefers-reduced-motion') }));
const node = () => document.body.appendChild(document.createElement('div'));
const css = (t: { css?: (t: number, u: number) => string }, at: number) => t.css!(at, 1 - at);

afterEach(() => {
  for (const name of tokens) root.removeProperty(name);
  vi.unstubAllGlobals();
});

describe('motionParams', () => {
  it('maps every step to its Ember token and the easing to the curve', () => {
    setTokens();
    expect(motionParams('instant').duration).toBe(120);
    expect(motionParams('fast').duration).toBe(180);
    expect(motionParams('exit').duration).toBe(170);
    expect(motionParams('standard').duration).toBe(240);
    expect(motionParams('emphasis').duration).toBe(340);
    expect(motionParams('exit').easing(0.5)).toBeLessThan(0.5);
    expect(motionParams('standard').easing(0.5)).toBeGreaterThan(0.5);
    expect(fadeAt(document.createElement('div'), { step: 'exit' }).easing?.(0.5)).toBeLessThan(0.5);
    const { easing } = motionParams();
    expect([easing(0), easing(1)]).toEqual([0, 1]);
    expect(easing(0.5)).toBeGreaterThan(0.5);
  });

  it('falls back to legacy duration aliases when new tokens are absent', () => {
    root.setProperty('--dur-instant', '100ms');
    root.setProperty('--dur-standard', '180ms');
    root.setProperty('--dur-fast', '140ms');
    expect(motionParams('instant').duration).toBe(100);
    expect(motionParams('standard').duration).toBe(180);
    expect(motionParams('fast').duration).toBe(140);
    expect(motionParams('exit').duration).toBe(140);
  });

  it('reads a token the minifier rewrote in seconds', () => {
    root.setProperty('--dur-base', '.2s');
    root.setProperty('--dur-emphasis', '.26s');
    expect(motionParams('standard').duration).toBe(200);
    expect(motionParams('emphasis').duration).toBe(260);
  });

  it('is zero under reduced motion, also when turned on after the first read', () => {
    setTokens();
    expect(motionParams('standard').duration).toBe(240);
    reducedMotion();
    expect(motionParams('standard').duration).toBe(0);
    expect(slide(null, rowEnter).duration).toBe(0);
  });

  it('is zero when the token is missing', () => {
    expect(motionParams('emphasis').duration).toBe(0);
  });
});

describe('transitions', () => {
  it('slide travels on the enter step, on either axis', () => {
    setTokens();
    const t = slide(null);
    expect(t.duration).toBe(280);
    expect(css(t, 0)).toContain('translateY(8px)');
    expect(css(t, 1)).toContain('translateY(0px)');
    expect(css(slide(null, { axis: 'x', amount: 12 }), 0)).toContain('translateX(12px)');
    expect(slide(null, rowEnter).duration).toBe(240);
  });

  it('rise, slideUp and slideDown differ in travel; skip ends them at once', () => {
    setTokens();
    expect(css(rise(null), 0)).toContain('translateY(8px)');
    expect(css(slideUp(null), 0)).toContain('translateY(10px)');
    expect(css(slideDown(null), 0)).toContain('translateY(-8px)');
    expect(rise(null, { skip: true }).duration).toBe(0);
    expect(slideUp(null, { skip: true }).duration).toBe(0);
  });

  it('fadeAt and collapse run fluidly on their steps and stop under reduced motion', () => {
    setTokens();
    expect(fadeAt(node()).duration).toBe(240);
    expect(css(fadeAt(node()), 0)).toBe('opacity: 0');
    expect(collapse(node()).duration).toBe(280);
    reducedMotion();
    for (const t of [rise(null), slideUp(null), slideDown(null), fadeAt(node()), collapse(node())]) {
      expect(t.duration).toBe(0);
    }
  });

  it('openuiReveal rises 8px in 280ms without a blur and collapses under reduced motion', () => {
    setTokens();
    const t = openuiReveal(null);
    expect(t.duration).toBe(280);
    expect(css(t, 0)).toContain('opacity:0');
    expect(css(t, 0)).toContain('translateY(8.00px)');
    expect(css(t, 0)).not.toContain('blur');
    expect(css(t, 1)).toContain('translateY(0.00px)');
    expect(css(t, 1)).not.toContain('blur');
    expect(openuiReveal(null, { skip: true }).duration).toBe(0);
    expect(openuiReveal(null, { delay: 40 }).delay).toBe(40);
    reducedMotion();
    expect(openuiReveal(null).duration).toBe(0);
  });

  it('arrive and launch settle with travel and scale but no blur, plus instant reduced fallbacks', () => {
    setTokens();
    const incoming = arrive(null);
    expect(incoming.duration).toBe(240);
    expect(css(incoming, 0)).toContain('opacity:0');
    expect(css(incoming, 0)).toContain('translateY(6.00px)');
    expect(css(incoming, 0)).not.toContain('blur');
    const sent = launch(null);
    expect(sent.duration).toBe(260);
    expect(css(sent, 0)).toContain('translateY(10.00px)');
    expect(css(sent, 0)).toContain('scale(0.970)');
    expect(css(sent, 0)).not.toContain('blur');
    expect(css(sent, 1)).toContain('scale(1.000)');
    expect(launch(null, { skip: true }).duration).toBe(0);
    reducedMotion();
    expect(arrive(null).duration).toBe(0);
    expect(launch(null).duration).toBe(0);
  });

  it('intentSwap is 220ms expo without blur and zero under reduced motion', () => {
    setTokens();
    const swap = intentSwap(null);
    expect(swap.duration).toBe(220);
    expect(css(swap, 0)).toContain('translateY(6px)');
    expect(css(swap, 0)).not.toContain('blur');
    reducedMotion();
    expect(intentSwap(null).duration).toBe(0);
  });
});

describe('flip', () => {
  it('is the binding animate:flip calls, with the scale as parameters', () => {
    expect(flip).toBeTypeOf('function');
    setTokens();
    expect(flipAnimation().duration).toBe(240);
    reducedMotion();
    expect(flipAnimation().duration).toBe(0);
  });

  it('flipReady gives a row the animation list Svelte asks for', () => {
    const el = document.createElement('div');
    flipReady(el);
    expect(el.getAnimations()).toEqual([]);
  });
});

describe('unified motion helpers', () => {
  it('reports reduced motion and zeroes stagger delays with 24ms/180ms defaults', () => {
    expect(isReducedMotion()).toBe(false);
    expect(staggerDelay(0)).toBe(0);
    expect(staggerDelay(1)).toBe(24);
    expect(staggerDelay(10)).toBe(180);
    expect(staggerDelay(3, 40, 100)).toBe(100);
    expect(staggerDelay(-2)).toBe(0);
    reducedMotion();
    expect(isReducedMotion()).toBe(true);
    expect(staggerDelay(5)).toBe(0);
  });

  it('exposes the Ember spring presets and snaps instantly under reduced motion', () => {
    expect(SPRING_SNAPPY).toEqual({ stiffness: 0.18, damping: 0.72, precision: 0.004 });
    expect(SPRING_GENTLE).toEqual({ stiffness: 0.11, damping: 0.76, precision: 0.004 });
    expect(SPRING_TACTILE).toEqual({ stiffness: 0.24, damping: 0.62, precision: 0.004 });
    expect(SPRING_REDUCED).toEqual({ stiffness: 1, damping: 1, precision: 0.001 });
    expect(springConfig()).toEqual(SPRING_SNAPPY);
    expect(springConfig('gentle')).toEqual(SPRING_GENTLE);
    expect(springConfig('tactile')).toEqual(SPRING_TACTILE);
    const spring = createSpring(2, 'gentle');
    expect(spring.current).toBe(2);
    spring.set(10, { instant: true });
    expect(spring.current).toBe(10);
    reducedMotion();
    expect(springConfig()).toEqual(SPRING_REDUCED);
    const instant = createSpring(1, 'snappy');
    instant.set(7);
    expect(instant.current).toBe(7);
  });

  it('creates tweens that snap instantly under reduced motion', () => {
    setTokens();
    const zero = createTween(2, { duration: 0 });
    expect(zero.current).toBe(2);
    zero.set(10);
    expect(zero.current).toBe(10);
    reducedMotion();
    const reduced = createTween(1);
    expect(reduced.current).toBe(1);
    reduced.set(7);
    expect(reduced.current).toBe(7);
  });

  it('popPanel and viewSwap use fluid motion and opacity-only reduced cues', () => {
    setTokens();
    const panel = popPanel(null);
    expect(panel.duration).toBe(180);
    expect(css(panel, 0)).toContain('translateY(-4.00px)');
    expect(css(panel, 0)).toContain('scale(0.970)');
    expect(popPanel(null, { skip: true }).duration).toBe(0);
    const swap = viewSwap(null);
    expect(swap.duration).toBe(240);
    expect(css(swap, 0)).toContain('translateY(6.00px)');
    expect(css(swap, 0)).not.toContain('blur');
    reducedMotion();
    const reducedPanel = popPanel(null);
    const reducedSwap = viewSwap(null);
    expect(reducedPanel.duration).toBe(0);
    expect(reducedSwap.duration).toBe(0);
    expect(css(reducedPanel, 0)).toBe('opacity: 0;');
    expect(css(reducedSwap, 0)).toBe('opacity: 0;');
  });

  it('viewSwap slides horizontally in both directions and accepts the exit step', () => {
    setTokens();
    const forward = viewSwap(null, { axis: 'x', direction: 1 });
    expect(forward.duration).toBe(240);
    expect(css(forward, 0)).toContain('opacity: 0');
    expect(css(forward, 0)).toContain('translateX(14.00px)');
    expect(css(forward, 0)).not.toContain('blur');
    const backward = viewSwap(null, { axis: 'x', direction: -1 });
    expect(css(backward, 0)).toContain('translateX(-14.00px)');
    expect(viewSwap(null, { axis: 'x', step: 'exit' }).duration).toBe(170);
    expect(viewSwap(null, { axis: 'x', skip: true }).duration).toBe(0);
  });

  it('sheetSlide travels from the chosen edge with expo easing', () => {
    setTokens();
    const bottom = sheetSlide(null);
    expect(bottom.duration).toBe(280);
    expect(css(bottom, 0)).toContain('translateY(100.00%)');
    expect(css(bottom, 0.5)).toContain('translateY(50.00%)');
    expect(css(bottom, 1)).toContain('none');
    expect(css(sheetSlide(null, { side: 'right' }), 0)).toContain('translateX(100.00%)');
    expect(css(sheetSlide(null, { side: 'right' }), 0.5)).toContain('translateX(50.00%)');
    expect(sheetSlide(null, { skip: true }).duration).toBe(0);
    reducedMotion();
    const reduced = sheetSlide(null, { side: 'right' });
    expect(reduced.duration).toBe(0);
    expect(css(reduced, 0)).toBe('opacity: 0;');
  });

  it('exports the shared motion class names', () => {
    expect(MOTION_CLASS).toEqual({
      press: 'ui-press',
      popup: 'ui-popup',
      backdrop: 'ui-backdrop',
      drawerBottom: 'ui-drawer-bottom',
      drawerRight: 'ui-drawer-right',
      radarCore: 'radar-core',
      radarRing: 'radar-ring',
      beam: 'composer-beam',
      shimmer: 'live-shimmer',
      streamBeam: 'stream-beam'
    });
  });
});

type AnimateStubCall = {
  target: Element;
  keyframes: Keyframe[] | PropertyIndexedKeyframes | null;
  options: number | KeyframeAnimationOptions | undefined;
  animation: { cancelled: boolean; onfinish: null | (() => void) };
};
const animateCalls = () => (Element.prototype.animate as unknown as { calls: AnimateStubCall[] }).calls;
const flushMicrotasks = async () => {
  await Promise.resolve();
  await Promise.resolve();
};

describe('drawer push and matrix helpers', () => {
  it('animates drawer targets, settles once and clears transient styles', async () => {
    const a = node();
    const b = node();
    a.style.transform = 'translateX(12px)';
    let settled = 0;
    const cancel = animateDrawerPush(
      [
        { el: a, fromX: 12, toX: 0 },
        { el: b, fromX: 24, toX: 4 }
      ],
      { durationMs: 200, easing: 'ease-out', onSettle: () => { settled += 1; } }
    );
    expect(a.style.willChange).toBe('transform');
    expect(b.style.willChange).toBe('transform');
    const recorded = animateCalls().slice(-2);
    expect(recorded).toHaveLength(2);
    expect(recorded[0].target).toBe(a);
    expect(recorded[0].keyframes).toEqual([{ transform: 'translateX(12px)' }, { transform: 'translateX(0px)' }]);
    expect(recorded[0].options).toEqual({ duration: 200, easing: 'ease-out', fill: 'both' });
    expect(recorded[1].keyframes).toEqual([{ transform: 'translateX(24px)' }, { transform: 'translateX(4px)' }]);
    expect(settled).toBe(0);
    await flushMicrotasks();
    expect(settled).toBe(1);
    expect(a.style.willChange).toBe('');
    expect(a.style.transform).toBe('');
    expect(b.style.willChange).toBe('');
    expect(b.style.transform).toBe('');
    recorded[0].animation.onfinish?.();
    await flushMicrotasks();
    expect(settled).toBe(1);
    cancel();
    expect(settled).toBe(1);
  });

  it('cancels mid-flight without settling and clears willChange', async () => {
    const el = node();
    let settled = 0;
    const cancel = animateDrawerPush([{ el, fromX: 8, toX: 0 }], {
      durationMs: 200,
      easing: 'linear',
      onSettle: () => { settled += 1; }
    });
    expect(el.style.willChange).toBe('transform');
    cancel();
    expect(el.style.willChange).toBe('');
    expect(el.style.transform).toBe('');
    await flushMicrotasks();
    expect(settled).toBe(0);
    expect(animateCalls().at(-1)?.animation.cancelled).toBe(true);
  });

  it('settles synchronously under reduced motion, zero duration or missing animate', () => {
    const el = node();
    el.style.transform = 'translateX(20px)';
    el.style.willChange = 'transform';
    let settled = 0;
    const before = animateCalls().length;
    animateDrawerPush([{ el, fromX: 20, toX: 0 }], {
      durationMs: 0,
      easing: 'linear',
      onSettle: () => { settled += 1; }
    });
    expect(settled).toBe(1);
    expect(el.style.transform).toBe('');
    expect(el.style.willChange).toBe('');
    expect(animateCalls().length).toBe(before);
    reducedMotion();
    el.style.transform = 'translateX(20px)';
    el.style.willChange = 'transform';
    const cancel = animateDrawerPush([{ el, fromX: 20, toX: 0 }], {
      durationMs: 200,
      easing: 'linear',
      onSettle: () => { settled += 1; }
    });
    expect(settled).toBe(2);
    expect(el.style.transform).toBe('');
    expect(el.style.willChange).toBe('');
    expect(animateCalls().length).toBe(before);
    expect(() => cancel()).not.toThrow();
  });

  it('reads the x translation from the computed matrix and falls back to zero', () => {
    const el = node();
    expect(readTranslateX(el)).toBe(0);
    const style = { transform: 'matrix(1, 0, 0, 1, 23, 0)' };
    vi.stubGlobal('getComputedStyle', vi.fn(() => style));
    class MatrixStub {
      m41: number;
      constructor(value: string) {
        const parts = value.match(/\(([^)]+)\)/)?.[1].split(',').map(Number) ?? [];
        this.m41 = parts[4] ?? 0;
      }
    }
    vi.stubGlobal('DOMMatrix', MatrixStub);
    expect(readTranslateX(el)).toBe(23);
    vi.stubGlobal('DOMMatrix', undefined);
    expect(readTranslateX(el)).toBe(0);
    style.transform = 'none';
    vi.stubGlobal('DOMMatrix', MatrixStub);
    expect(readTranslateX(el)).toBe(0);
  });

  it('reads CSS timing tokens when present and falls back when absent', () => {
    expect(cssTiming('standard', 240, '--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)')).toEqual({
      durationMs: 240,
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
    });
    expect(cssTiming('instant', 120, '', 'linear')).toEqual({
      durationMs: 120,
      easing: 'linear'
    });
    setTokens();
    root.setProperty('--dur-base', '260ms');
    root.setProperty('--ease-exit', 'cubic-bezier(0.4, 0, 1, 1)');
    expect(cssTiming('standard', 240, '--ease-out-expo', 'fallback')).toEqual({
      durationMs: 260,
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
    });
    expect(cssTiming('exit', 170, '--ease-exit', 'fallback')).toEqual({
      durationMs: 170,
      easing: 'cubic-bezier(0.4, 0, 1, 1)'
    });
  });
});
