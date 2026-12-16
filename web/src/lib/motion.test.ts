import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  arrive, collapse, createSpring, createTween, fadeAt, flip, flipAnimation, flipReady, intentSwap,
  isReducedMotion, launch, MOTION_CLASS, motionParams, openuiReveal, popPanel, rise, rowEnter,
  sheetSlide, slide, slideDown, slideUp, springConfig, SPRING_GENTLE, SPRING_REDUCED, SPRING_SNAPPY,
  SPRING_TACTILE, staggerDelay, viewSwap
} from './motion';

const root = document.documentElement.style;
const tokens = ['--dur-micro', '--dur-instant', '--dur-base', '--dur-standard', '--dur-emphasis', '--dur-enter', '--ease-smooth', '--ease-out-expo'];
const setTokens = () => {
  root.setProperty('--dur-micro', '120ms');
  root.setProperty('--dur-base', '240ms');
  root.setProperty('--dur-emphasis', '340ms');
  root.setProperty('--dur-enter', '280ms');
  root.setProperty('--ease-out-expo', 'cubic-bezier(0.22, 1, 0.36, 1)');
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
    expect(motionParams('standard').duration).toBe(240);
    expect(motionParams('emphasis').duration).toBe(340);
    const { easing } = motionParams();
    expect([easing(0), easing(1)]).toEqual([0, 1]);
    expect(easing(0.5)).toBeGreaterThan(0.5);
  });

  it('falls back to legacy duration aliases when new tokens are absent', () => {
    root.setProperty('--dur-instant', '100ms');
    root.setProperty('--dur-standard', '180ms');
    expect(motionParams('instant').duration).toBe(100);
    expect(motionParams('standard').duration).toBe(180);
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
  it('slide travels on the emphasis step, on either axis', () => {
    setTokens();
    const t = slide(null);
    expect(t.duration).toBe(340);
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

  it('openuiReveal rises 8px with a 1px blur in 320ms and collapses under reduced motion', () => {
    setTokens();
    const t = openuiReveal(null);
    expect(t.duration).toBe(320);
    expect(css(t, 0)).toContain('opacity:0');
    expect(css(t, 0)).toContain('translateY(8.00px)');
    expect(css(t, 0)).toContain('blur(1.00px)');
    expect(css(t, 1)).toContain('translateY(0.00px)');
    expect(css(t, 1)).toContain('blur(0.00px)');
    expect(openuiReveal(null, { skip: true }).duration).toBe(0);
    expect(openuiReveal(null, { delay: 40 }).delay).toBe(40);
    reducedMotion();
    expect(openuiReveal(null).duration).toBe(0);
  });

  it('arrive and launch settle with directional blur, scale and instant reduced fallbacks', () => {
    setTokens();
    const incoming = arrive(null);
    expect(incoming.duration).toBe(240);
    expect(css(incoming, 0)).toContain('opacity:0');
    expect(css(incoming, 0)).toContain('translateY(6.00px)');
    expect(css(incoming, 0)).toContain('blur(1.00px)');
    const sent = launch(null);
    expect(sent.duration).toBe(260);
    expect(css(sent, 0)).toContain('translateY(10.00px)');
    expect(css(sent, 0)).toContain('scale(0.970)');
    expect(css(sent, 0)).toContain('blur(1.50px)');
    expect(css(sent, 1)).toContain('scale(1.000)');
    expect(launch(null, { skip: true }).duration).toBe(0);
    reducedMotion();
    expect(arrive(null).duration).toBe(0);
    expect(launch(null).duration).toBe(0);
  });

  it('intentSwap is 220ms expo and zero under reduced motion', () => {
    setTokens();
    const swap = intentSwap(null);
    expect(swap.duration).toBe(220);
    expect(css(swap, 0)).toContain('translateY(6px)');
    expect(css(swap, 0)).toContain('blur(1.50px)');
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
    expect(panel.duration).toBe(240);
    expect(css(panel, 0)).toContain('translateY(-4.00px)');
    expect(css(panel, 0)).toContain('scale(0.970)');
    expect(popPanel(null, { skip: true }).duration).toBe(0);
    const swap = viewSwap(null);
    expect(swap.duration).toBe(280);
    expect(css(swap, 0)).toContain('translateY(6.00px)');
    expect(css(swap, 0)).toContain('blur(1.20px)');
    reducedMotion();
    const reducedPanel = popPanel(null);
    const reducedSwap = viewSwap(null);
    expect(reducedPanel.duration).toBe(0);
    expect(reducedSwap.duration).toBe(0);
    expect(css(reducedPanel, 0)).toBe('opacity: 0;');
    expect(css(reducedSwap, 0)).toBe('opacity: 0;');
  });

  it('sheetSlide travels from the chosen edge with expo easing', () => {
    setTokens();
    const bottom = sheetSlide(null);
    expect(bottom.duration).toBe(320);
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
