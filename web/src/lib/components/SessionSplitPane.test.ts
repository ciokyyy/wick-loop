import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { createRawSnippet, onDestroy } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import RetryRow from './RetryRow.svelte';
import SessionSplitPane from './SessionSplitPane.svelte';
import '$lib/plugins/builtins';
import { api } from '$lib/api';
import { pluginStore } from '$lib/plugins/store.svelte';
import { resolveSlot } from '$lib/plugins/slots.svelte';
import type { RightPanelItem } from '$lib/plugins/types';
import { finishHeld, holdAnimations } from '../../test-motion';

const runtimeMocks = vi.hoisted(() => ({ mountExternalPlugin: vi.fn() }));
vi.mock('$lib/plugins/runtime', () => ({ mountExternalPlugin: runtimeMocks.mountExternalPlugin }));

const panel: RightPanelItem = {
  id: 'demo.inspector',
  pluginId: 'core',
  order: 10,
  title: 'Demo Inspector',
  icon: 'panel-right',
  component: RetryRow
};

const second: RightPanelItem = {
  id: 'demo.second',
  pluginId: 'core',
  order: 20,
  title: 'Second Panel',
  icon: 'panel-right',
  component: RetryRow
};

const mobilePlugin: RightPanelItem = {
  id: 'mobile.editor',
  pluginId: 'demo-panel',
  externalPluginId: 'demo-panel',
  entry: 'ui/panel.mjs',
  order: 15,
  title: 'Editor',
  icon: 'layout',
  mobile: 'tab'
};

const framelessPlugin: RightPanelItem = {
  id: 'frameless.editor',
  pluginId: 'demo-panel',
  externalPluginId: 'demo-panel',
  entry: 'ui/editor.mjs',
  order: 16,
  title: 'Editor',
  icon: 'layout',
  frameless: true
};

const children = createRawSnippet(() => ({ render: () => '<p>main session</p>' }));

function rect(width: number): DOMRect {
  return {
    width,
    height: 800,
    top: 0,
    left: 0,
    right: width,
    bottom: 800,
    x: 0,
    y: 0,
    toJSON: () => ({})
  } as DOMRect;
}

function panelPct(el: HTMLElement) {
  const m = el.getAttribute('style')?.match(/--resizable-panel-size:\s*([\d.]+)%/);
  return parseFloat(m?.[1] ?? 'NaN');
}

function setup(extra: Record<string, unknown> = {}, width = 1000) {
  Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: width });
  return render(SessionSplitPane, {
    open: true,
    panels: [panel],
    activeId: panel.id,
    children,
    ...extra
  });
}

function stubResizeObserver() {
  const callbacks: ResizeObserverCallback[] = [];
  class Observer {
    constructor(callback: ResizeObserverCallback) {
      callbacks.push(callback);
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  vi.stubGlobal('ResizeObserver', Observer);
  return {
    count: () => callbacks.length,
    trigger: () => {
      for (const callback of callbacks) callback([], {} as ResizeObserver);
    }
  };
}

function mockPluginMount() {
  let count = 0;
  let close: (() => void) | undefined;
  runtimeMocks.mountExternalPlugin.mockImplementation(async (hostEl: Element, opts: { hostApiOptions?: { panel?: { close?: () => void } } }) => {
    count += 1;
    close = opts.hostApiOptions?.panel?.close;
    const shadow = hostEl.shadowRoot ?? hostEl.attachShadow({ mode: 'open' });
    shadow.innerHTML = `<span data-testid="plugin-mounted">mounted ${count}</span>`;
    return { unmount: vi.fn() };
  });
  return { count: () => count, close: () => close };
}

afterEach(async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  localStorage.clear();
  runtimeMocks.mountExternalPlugin.mockReset();
  vi.unstubAllGlobals();
});

describe('SessionSplitPane', () => {
  it('renders no panel or separator while closed', () => {
    setup({ open: false });
    expect(screen.getByText('main session')).toBeTruthy();
    expect(screen.queryByTestId('right-panel')).toBeNull();
    expect(screen.queryByRole('separator')).toBeNull();
  });

  it('mounts the active built-in panel when opened and switches plugins', async () => {
    const view = setup({ panels: [panel, second] });
    expect(screen.getByText('main session')).toBeTruthy();
    expect(screen.getByTestId('right-panel').textContent).toContain('Demo Inspector');
    expect(screen.getByTestId('retry-row')).toBeTruthy();
    const trigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(trigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Second Panel', hidden: true }));
    expect(screen.getByTestId('right-panel').textContent).toContain('Second Panel');
    expect(view.container.querySelectorAll('[data-testid="retry-row"]').length).toBe(1);
  });

  it('slides right-panel tabs horizontally and blocks the departing panel', async () => {
    setup({ panels: [panel, second] });
    const stage = screen.getByTestId('right-panel').querySelector('.ui-mobile-stage') as HTMLElement;
    expect(stage).toBeTruthy();
    const first = stage.firstElementChild as HTMLElement;
    const held = holdAnimations();
    const trigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(trigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Second Panel', hidden: true }));
    await waitFor(() => expect(stage.children.length).toBe(2));
    const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
    await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
    const enter = held.find((a) => a.target === incoming)!;
    expect(JSON.stringify(enter.keyframes)).toContain('translateX(14.00px)');
    expect(Number(enter.options.duration)).toBe(240);
    expect(held.some((a) => a.target === first && Number(a.options.duration) === 170)).toBe(true);
    expect(first.inert).toBe(true);
    expect(first.style.pointerEvents).toBe('none');
    expect(incoming.inert).not.toBe(true);
    finishHeld(held);
    await waitFor(() => expect(stage.children.length).toBe(1));
    expect(stage.firstElementChild).toBe(incoming);

    held.length = 0;
    const backTrigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(backTrigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Demo Inspector', hidden: true }));
    await waitFor(() => expect(stage.children.length).toBe(2));
    const back = Array.from(stage.children).find((el) => el !== incoming) as HTMLElement;
    await waitFor(() => expect(held.some((a) => a.target === back)).toBe(true));
    const backEnter = held.find((a) => a.target === back)!;
    expect(JSON.stringify(backEnter.keyframes)).toContain('translateX(-14.00px)');
    expect(incoming.inert).toBe(true);
    expect(incoming.style.pointerEvents).toBe('none');
    finishHeld(held);
    await waitFor(() => expect(stage.children.length).toBe(1));
  });

  it('restores the active panel when a tab reversal interrupts the transition', async () => {
    setup({ panels: [panel, second] });
    const stage = screen.getByTestId('right-panel').querySelector('.ui-mobile-stage') as HTMLElement;
    const held = holdAnimations();
    const trigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(trigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Second Panel', hidden: true }));
    await waitFor(() => expect(stage.children.length).toBe(2));
    const backTrigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(backTrigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Demo Inspector', hidden: true }));
    await waitFor(() => {
      const active = Array.from(stage.children).filter(
        (el) => !(el as HTMLElement).inert && (el as HTMLElement).style.pointerEvents !== 'none'
      );
      expect(active.length).toBe(1);
    });
    expect(screen.getByTestId('right-panel').querySelector('header')?.textContent).toContain('Demo Inspector');
    finishHeld(held);
  });

  it('slides right-panel tabs horizontally inside the compact drawer', async () => {
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 800 });
    render(SessionSplitPane, { open: true, panels: [panel, second], activeId: panel.id, children });
    const stage = screen.getByTestId('right-panel').querySelector('.ui-mobile-stage') as HTMLElement;
    const first = stage.firstElementChild as HTMLElement;
    const held = holdAnimations();
    const trigger = screen.getByTestId('right-panel').querySelector('header button') as HTMLElement;
    await fireEvent.click(trigger);
    await fireEvent.click(screen.getByRole('option', { name: 'Second Panel', hidden: true }));
    await waitFor(() => expect(stage.children.length).toBe(2));
    const incoming = Array.from(stage.children).find((el) => el !== first) as HTMLElement;
    await waitFor(() => expect(held.some((a) => a.target === incoming)).toBe(true));
    const enter = held.find((a) => a.target === incoming)!;
    expect(JSON.stringify(enter.keyframes)).toContain('translateX(14.00px)');
    expect(Number(enter.options.duration)).toBe(240);
    expect(first.inert).toBe(true);
    expect(first.style.pointerEvents).toBe('none');
    finishHeld(held);
  });

  it('clamps pointer drag and keyboard resize to bounds and persists width', async () => {
    const view = setup();
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () => rect(1000);
    const main = view.container.querySelector('#main') as HTMLElement;
    const right = screen.getByTestId('right-panel') as HTMLElement;
    const separator = screen.getByRole('separator') as HTMLElement;
    const panelRect = (left: number, width: number) =>
      ({ ...rect(width), left, x: left, right: left + width }) as DOMRect;
    main.getBoundingClientRect = () => panelRect(0, 580);
    right.getBoundingClientRect = () => panelRect(580, 420);
    separator.getBoundingClientRect = () => ({ ...panelRect(580, 1), height: 800 }) as DOMRect;
    const pct = () => panelPct(right);
    await waitFor(() => expect(panelPct(right)).toBeCloseTo(42, 1));
    await fireEvent.pointerDown(separator, {
      clientX: 580, clientY: 400, button: 0, isPrimary: true, pointerId: 1, pointerType: 'mouse'
    });
    await fireEvent.pointerMove(document, { clientX: 50, clientY: 400, buttons: 1, pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(pct()).toBeCloseTo(60, 1));
    await fireEvent.pointerUp(document, { pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('600'));
    await fireEvent.pointerDown(separator, {
      clientX: 580, clientY: 400, button: 0, isPrimary: true, pointerId: 1, pointerType: 'mouse'
    });
    await fireEvent.pointerMove(document, { clientX: 900, clientY: 400, buttons: 1, pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(pct()).toBeCloseTo(32, 1));
    await fireEvent.pointerUp(document, { pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('320'));
    await fireEvent.keyDown(separator, { key: 'ArrowLeft' });
    expect(pct()).toBeCloseTo(34, 1);
    await fireEvent.keyUp(separator, { key: 'ArrowLeft' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('340'));
    for (let i = 0; i < 30; i += 1) await fireEvent.keyDown(separator, { key: 'ArrowLeft' });
    expect(pct()).toBeCloseTo(60, 1);
    await fireEvent.keyUp(separator, { key: 'ArrowLeft' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('600'));
    for (let i = 0; i < 30; i += 1) await fireEvent.keyDown(separator, { key: 'ArrowRight' });
    expect(pct()).toBeCloseTo(32, 1);
    await fireEvent.keyUp(separator, { key: 'ArrowRight' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('320'));
  });

  it('closes on Escape and invokes the close callback', async () => {
    const onclose = vi.fn();
    setup({ onclose });
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledWith('core');
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
  });

  it('opens as a compact slide-over drawer with width bounded above 640px', async () => {
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 800 });
    const onclose = vi.fn();
    render(SessionSplitPane, { open: true, panels: [panel], activeId: panel.id, onclose, children });
    const right = screen.getByTestId('right-panel');
    expect(right.className).toContain('ui-drawer-right');
    expect(right.style.width).toBe('420px');
    expect(right.getAttribute('aria-label')).toBe('Demo Inspector');
    expect(screen.queryByRole('separator')).toBeNull();
    const backdrop = document.querySelector('.ui-backdrop') as HTMLElement;
    expect(backdrop).toBeTruthy();
    await fireEvent.pointerDown(backdrop, { button: 0, pointerId: 1, pointerType: 'mouse' });
    await fireEvent.pointerUp(backdrop, { button: 0, pointerId: 1, pointerType: 'mouse' });
    await fireEvent.click(backdrop);
    await waitFor(() => expect(onclose).toHaveBeenCalledWith('core'));
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
    expect(document.querySelector('.ui-backdrop')).toBeNull();
  });

  it('renders the compact drawer at 100% width at and below 640px', () => {
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 390 });
    render(SessionSplitPane, { open: true, panels: [panel], activeId: panel.id, children });
    const right = screen.getByTestId('right-panel');
    expect(right.style.width).toBe('100%');
    expect(right.className).toContain('ui-drawer-right');
    expect(document.querySelector('.ui-backdrop')).toBeTruthy();
  });

  it('closes the compact drawer on Escape through onOpenChange once', async () => {
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 800 });
    const onclose = vi.fn();
    render(SessionSplitPane, { open: true, panels: [panel], activeId: panel.id, onclose, children });
    const right = screen.getByTestId('right-panel');
    await fireEvent.keyDown(right, { key: 'Escape' });
    await waitFor(() => expect(onclose).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
  });

  it('applies the panel default width and invokes reload', async () => {
    const onreload = vi.fn();
    setup({ panels: [{ ...panel, defaultWidth: 380 }], onreload });
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(38, 1));
    await fireEvent.click(screen.getByTitle('Reload panel'));
    expect(onreload).toHaveBeenCalledWith('core');
  });

  it('applies a percent defaultWidth on open', async () => {
    const resize = stubResizeObserver();
    const view = setup({ panels: [{ ...panel, defaultWidth: '50%' }] });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () => rect(1000);
    await waitFor(() => expect(resize.count()).toBeGreaterThan(0));
    resize.trigger();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(50, 1));
  });

  it('re-derives a percent defaultWidth after container resize while not user-sized', async () => {
    const resize = stubResizeObserver();
    const view = setup({ panels: [{ ...panel, defaultWidth: '50%' }] });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    let width = 1000;
    container.getBoundingClientRect = () => rect(width);
    await waitFor(() => expect(resize.count()).toBeGreaterThan(0));
    resize.trigger();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(50, 1));
    width = 800;
    resize.trigger();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(50, 1));
  });

  it('ignores a percent defaultWidth after the user resizes the panel', async () => {
    const resize = stubResizeObserver();
    const view = setup({ panels: [{ ...panel, defaultWidth: '60%' }] });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    let width = 1000;
    container.getBoundingClientRect = () => rect(width);
    await waitFor(() => expect(resize.count()).toBeGreaterThan(0));
    resize.trigger();
    const right = screen.getByTestId('right-panel') as HTMLElement;
    await waitFor(() => expect(panelPct(right)).toBeCloseTo(60, 1));
    const main = view.container.querySelector('#main') as HTMLElement;
    const separator = screen.getByRole('separator') as HTMLElement;
    const panelRect = (left: number, panelWidth: number) =>
      ({ ...rect(panelWidth), left, x: left, right: left + panelWidth }) as DOMRect;
    main.getBoundingClientRect = () => panelRect(0, 400);
    right.getBoundingClientRect = () => panelRect(400, 600);
    separator.getBoundingClientRect = () => ({ ...panelRect(400, 1), height: 800 }) as DOMRect;
    await fireEvent.pointerDown(separator, {
      clientX: 400, clientY: 400, button: 0, isPrimary: true, pointerId: 1, pointerType: 'mouse'
    });
    await fireEvent.pointerMove(document, { clientX: 600, clientY: 400, buttons: 1, pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(panelPct(right)).toBeCloseTo(40, 1));
    await fireEvent.pointerUp(document, { pointerId: 1, pointerType: 'mouse' });
    await waitFor(() => expect(localStorage.getItem('wick:right-panel-width')).toBe('400'));
    width = 800;
    resize.trigger();
    await waitFor(() => expect(panelPct(right)).toBeCloseTo(50, 1));
  });

  it('clamps a small percent defaultWidth to the 320px minimum', async () => {
    const resize = stubResizeObserver();
    const view = setup({ panels: [{ ...panel, defaultWidth: '10%' }] });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () => rect(1000);
    await waitFor(() => expect(resize.count()).toBeGreaterThan(0));
    resize.trigger();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(32, 1));
  });

  it('clamps a large percent defaultWidth to the 60% maximum', async () => {
    const resize = stubResizeObserver();
    const view = setup({ panels: [{ ...panel, defaultWidth: '80%' }] });
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () => rect(1000);
    await waitFor(() => expect(resize.count()).toBeGreaterThan(0));
    resize.trigger();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel') as HTMLElement)).toBeCloseTo(60, 1));
  });
  it('shows the mobile Session and panel bar for flagged panels when compact', () => {
    const flagged = { ...mobilePlugin, component: RetryRow };
    setup({ open: false, panels: [flagged], activeId: flagged.id }, 390);
    expect(screen.getByRole('radiogroup', { name: 'Session and panels' })).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'Session' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('radio', { name: 'Editor' }).getAttribute('aria-checked')).toBe('false');
    expect(screen.queryByTestId('right-panel')).toBeNull();
  });

  it('hides the mobile bar on desktop', () => {
    const flagged = { ...mobilePlugin, component: RetryRow };
    setup({ open: false, panels: [flagged], activeId: flagged.id }, 1000);
    expect(screen.queryByRole('radiogroup', { name: 'Session and panels' })).toBeNull();
  });

  it('hides the mobile bar on compact without a flagged panel', () => {
    setup({ open: false, panels: [panel], activeId: panel.id }, 390);
    expect(screen.queryByRole('radiogroup', { name: 'Session and panels' })).toBeNull();
  });

  it('switches sides with a stacked stage while keeping the flagged panel mounted', async () => {
    const mount = mockPluginMount();
    setup({ open: false, panels: [mobilePlugin], activeId: mobilePlugin.id, projectId: 'p1' }, 390);
    const sessionSide = screen.getByTestId('mobile-session-side');
    const stage = sessionSide.parentElement!;
    expect(stage.classList.contains('ui-mobile-stage')).toBe(true);
    expect(sessionSide.classList.contains('absolute')).toBe(false);
    const sessionTab = screen.getByRole('radio', { name: 'Session' });
    const editorTab = screen.getByRole('radio', { name: 'Editor' });
    await waitFor(() => expect(sessionSide.style.visibility).toBe('visible'));
    expect(sessionSide.inert).toBe(false);
    await fireEvent.click(editorTab);
    await waitFor(() => expect(mount.count()).toBe(1));
    const panelSide = screen.getByTestId('right-panel');
    expect(editorTab.getAttribute('aria-checked')).toBe('true');
    await waitFor(() => expect(panelSide.style.visibility).toBe('visible'));
    expect(panelSide.classList.contains('absolute')).toBe(false);
    await waitFor(() => expect(sessionSide.style.visibility).toBe('hidden'));
    expect(sessionSide.inert).toBe(true);
    expect(sessionSide.getAttribute('aria-hidden')).toBe('true');
    expect(panelSide.inert).toBe(false);
    expect(panelSide.getAttribute('aria-hidden')).toBeNull();
    await fireEvent.click(sessionTab);
    expect(sessionTab.getAttribute('aria-checked')).toBe('true');
    await waitFor(() => expect(panelSide.style.visibility).toBe('hidden'));
    expect(panelSide.inert).toBe(true);
    expect(panelSide.getAttribute('aria-hidden')).toBe('true');
    await waitFor(() => expect(sessionSide.style.visibility).toBe('visible'));
    expect(sessionSide.inert).toBe(false);
    expect(screen.getByTestId('right-panel')).toBe(panelSide);
    expect(mount.count()).toBe(1);
    await fireEvent.click(editorTab);
    await waitFor(() => expect(panelSide.style.visibility).toBe('visible'));
    expect(sessionSide.style.visibility).toBe('hidden');
    expect(mount.count()).toBe(1);
  });

  it('keeps the feed scroll position across a mobile tab round trip', async () => {
    mockPluginMount();
    const feedChildren = createRawSnippet(() => ({
      render: () => '<div data-testid="feed-scroller" style="height: 200px; overflow-y: auto"><div style="height: 2000px">feed</div></div>'
    }));
    setup({ open: false, panels: [mobilePlugin], activeId: mobilePlugin.id, projectId: 'p1', children: feedChildren }, 390);
    const scroller = screen.getByTestId('feed-scroller');
    scroller.scrollTop = 137;
    await fireEvent.click(screen.getByRole('radio', { name: 'Editor' }));
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('visible'));
    expect(scroller.scrollTop).toBe(137);
    expect(screen.getByTestId('feed-scroller')).toBe(scroller);
    await fireEvent.click(screen.getByRole('radio', { name: 'Session' }));
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('hidden'));
    expect(screen.getByTestId('feed-scroller')).toBe(scroller);
    expect(scroller.scrollTop).toBe(137);
  });

  it('returns to Session on Close, Escape and panel.close', async () => {
    const mount = mockPluginMount();
    const onclose = vi.fn();
    setup({ open: true, panels: [mobilePlugin], activeId: mobilePlugin.id, projectId: 'p1', onclose }, 390);
    await waitFor(() => expect(mount.count()).toBe(1));
    const sessionTab = screen.getByRole('radio', { name: 'Session' });
    const editorTab = screen.getByRole('radio', { name: 'Editor' });
    await fireEvent.click(screen.getByTitle('Close panel'));
    expect(sessionTab.getAttribute('aria-checked')).toBe('true');
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('hidden'));
    expect(onclose).toHaveBeenCalledWith('demo-panel');
    await fireEvent.click(editorTab);
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('visible'));
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(sessionTab.getAttribute('aria-checked')).toBe('true'));
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('hidden'));
    expect(onclose).toHaveBeenCalledTimes(2);
    await fireEvent.click(editorTab);
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('visible'));
    const close = mount.close();
    expect(close).toBeTypeOf('function');
    close?.();
    await waitFor(() => expect(sessionTab.getAttribute('aria-checked')).toBe('true'));
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('hidden'));
    expect(onclose).toHaveBeenCalledTimes(3);
  });

  it('shows a Menu page in the overlay and goes back one step at a time', async () => {
    const mount = mockPluginMount();
    setup({ open: true, panels: [mobilePlugin], activeId: 'core.hub', sessionId: 's1', projectId: 'p1' }, 390);
    expect(screen.queryByRole('tablist', { name: 'Right inspector' })).toBeNull();
    const menu = screen.getByRole('navigation', { name: 'Menu' });
    await fireEvent.click(within(menu).getByRole('button', { name: /Context/ }));
    expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('navigation', { name: 'Menu' })).toBeTruthy();
    expect(mount.count()).toBe(0);
  });

  it('renders a frameless plugin without the host header but with a desktop Close pill', async () => {
    const mount = mockPluginMount();
    const onclose = vi.fn();
    setup({ panels: [framelessPlugin], activeId: framelessPlugin.id, sessionId: 's1', projectId: 'p1', onclose });
    const rightPanel = screen.getByTestId('right-panel');
    expect(rightPanel.querySelector('header')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
    const close = screen.getByTitle('Close panel');
    expect(close.textContent).toContain('Close');
    await waitFor(() => expect(mount.count()).toBe(1));
    expect(rightPanel.querySelector('.plugin-host')).toBeTruthy();
    await fireEvent.click(close);
    expect(onclose).toHaveBeenCalledWith('demo-panel');
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
  });

  it('shows a visible close action over a compact frameless panel', async () => {
    const mount = mockPluginMount();
    setup({ panels: [framelessPlugin], activeId: framelessPlugin.id, sessionId: 's1', projectId: 'p1' }, 800);
    expect(screen.getByTitle('Close panel')).toBeTruthy();
    await waitFor(() => expect(mount.count()).toBe(1));
  });

  it('shows a visible close action on a frameless mobile-tab panel', async () => {
    mockPluginMount();
    const panel = { ...framelessPlugin, mobile: 'tab' as const };
    setup({ panels: [panel], activeId: panel.id, sessionId: 's1', projectId: 'p1' }, 390);
    await fireEvent.click(screen.getByRole('radio', { name: 'Editor' }));
    const close = screen.getByTitle('Close panel');
    expect(close).toBeTruthy();
    await fireEvent.click(close);
    await waitFor(() => expect(screen.getByTestId('right-panel').style.visibility).toBe('hidden'));
  });

  it('pushes desktop right panel and main content via WAAPI and settles layout', async () => {
    const handles: {
      target: Element;
      keyframes: Keyframe[];
      options: KeyframeAnimationOptions;
      cancelled: boolean;
      finish: () => void;
    }[] = [];
    Element.prototype.animate = function (this: Element, keyframes: Keyframe[] | PropertyIndexedKeyframes | null, options?: number | KeyframeAnimationOptions) {
      let onfinish: (() => void) | null = null;
      let oncancel: (() => void) | null = null;
      let resolveFinished: (v: Animation) => void = () => {};
      let rejectFinished: (r?: unknown) => void = () => {};
      const finished = new Promise<Animation>((resolve, reject) => {
        resolveFinished = resolve;
        rejectFinished = reject;
      });
      finished.catch(() => {});
      let playState: AnimationPlayState = 'running';
      const record = {
        target: this,
        keyframes: (Array.isArray(keyframes) ? keyframes : []) as Keyframe[],
        options: (typeof options === 'number' ? { duration: options } : (options ?? {})) as KeyframeAnimationOptions,
        cancelled: false,
        finish() {
          if (record.cancelled) return;
          playState = 'finished';
          resolveFinished(animation);
          onfinish?.();
        }
      };
      const animation = {
        get playState() { return playState; },
        currentTime: 0,
        effect: null,
        get onfinish() { return onfinish; },
        set onfinish(fn) { onfinish = fn; },
        get oncancel() { return oncancel; },
        set oncancel(fn) { oncancel = fn; },
        finished,
        cancel() {
          if (record.cancelled) return;
          record.cancelled = true;
          playState = 'idle';
          rejectFinished(new DOMException('Aborted', 'AbortError'));
          oncancel?.();
        }
      } as unknown as Animation;
      handles.push(record);
      return animation;
    };

    const view = setup({ open: false }, 1000);
    await view.rerender({ open: true, panels: [panel], activeId: panel.id, children });
    const rightPanel = screen.getByTestId('right-panel');
    expect(getComputedStyle(rightPanel).animationName).toBe('none');
    expect(panelPct(rightPanel)).toBe(0);
    expect(handles.length).toBe(2);
    expect(handles[0].keyframes).toEqual([{ transform: 'translateX(420px)' }, { transform: 'translateX(0px)' }]);
    expect(handles[0].options.duration).toBe(240);
    expect(handles[1].keyframes).toEqual([{ transform: 'translateX(0px)' }, { transform: 'translateX(-210px)' }]);
    expect(localStorage.getItem('wick:right-panel-width')).toBeNull();

    handles[0].finish();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel'))).toBeCloseTo(42, 1));
    expect(localStorage.getItem('wick:right-panel-width')).toBeNull();

    await view.rerender({ open: false, panels: [panel], activeId: panel.id, children });
    expect(screen.getByTestId('right-panel')).toBeTruthy();
    expect(panelPct(screen.getByTestId('right-panel'))).toBe(0);
    const exitCalls = handles.slice(-2);
    expect(exitCalls[0].keyframes).toEqual([{ transform: 'translateX(0px)' }, { transform: 'translateX(420px)' }]);
    expect(exitCalls[0].options.duration).toBe(170);
    expect(exitCalls[1].keyframes).toEqual([{ transform: 'translateX(-210px)' }, { transform: 'translateX(0px)' }]);

    exitCalls[0].finish();
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
  });

  it('mounts panelContent once across desktop enter, open, and exit', async () => {
    const unmount = vi.fn();
    runtimeMocks.mountExternalPlugin.mockReset();
    runtimeMocks.mountExternalPlugin.mockResolvedValue({ unmount });
    const handles: Array<{ finish: () => void }> = [];
    Element.prototype.animate = () => {
      let onfinish: (() => void) | null = null;
      let playState: AnimationPlayState = 'running';
      const animation = {
        get playState() { return playState; },
        set onfinish(fn: (() => void) | null) { onfinish = fn; },
        get onfinish() { return onfinish; },
        oncancel: null,
        finished: Promise.resolve(),
        cancel() { playState = 'idle'; }
      } as unknown as Animation;
      handles.push({
        finish() {
          playState = 'finished';
          onfinish?.();
        }
      });
      return animation;
    };
    const extPanel: RightPanelItem = {
      id: 'ext.inspector',
      pluginId: 'demo-panel',
      externalPluginId: 'demo-panel',
      entry: 'ui/panel.mjs',
      order: 10,
      title: 'External Inspector',
      icon: 'panel-right'
    };
    const view = setup({ open: false, panels: [extPanel], activeId: extPanel.id }, 1000);
    expect(runtimeMocks.mountExternalPlugin).not.toHaveBeenCalled();

    await view.rerender({ open: true, panels: [extPanel], activeId: extPanel.id, children });
    await waitFor(() => expect(runtimeMocks.mountExternalPlugin).toHaveBeenCalledTimes(1));
    expect(unmount).not.toHaveBeenCalled();

    handles[0].finish();
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel'))).toBeCloseTo(42, 1));
    expect(runtimeMocks.mountExternalPlugin).toHaveBeenCalledTimes(1);
    expect(unmount).not.toHaveBeenCalled();

    await view.rerender({ open: false, panels: [extPanel], activeId: extPanel.id, children });
    expect(runtimeMocks.mountExternalPlugin).toHaveBeenCalledTimes(1);
    expect(unmount).not.toHaveBeenCalled();

    handles.at(-2)!.finish();
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
    expect(unmount).toHaveBeenCalledTimes(1);
  });

  it('reverses desktop push mid-flight and settles immediately on compact or handle drag', async () => {
    const handles: {
      target: Element;
      keyframes: Keyframe[];
      cancelled: boolean;
      finish: () => void;
    }[] = [];
    Element.prototype.animate = function (this: Element, keyframes: Keyframe[] | PropertyIndexedKeyframes | null) {
      let onfinish: (() => void) | null = null;
      let oncancel: (() => void) | null = null;
      let resolveFinished: (v: Animation) => void = () => {};
      let rejectFinished: (r?: unknown) => void = () => {};
      const finished = new Promise<Animation>((resolve, reject) => {
        resolveFinished = resolve;
        rejectFinished = reject;
      });
      finished.catch(() => {});
      let playState: AnimationPlayState = 'running';
      const record = {
        target: this,
        keyframes: (Array.isArray(keyframes) ? keyframes : []) as Keyframe[],
        cancelled: false,
        finish() {
          if (record.cancelled) return;
          playState = 'finished';
          resolveFinished(animation);
          onfinish?.();
        }
      };
      const animation = {
        get playState() { return playState; },
        currentTime: 0,
        effect: null,
        get onfinish() { return onfinish; },
        set onfinish(fn) { onfinish = fn; },
        get oncancel() { return oncancel; },
        set oncancel(fn) { oncancel = fn; },
        finished,
        cancel() {
          if (record.cancelled) return;
          record.cancelled = true;
          playState = 'idle';
          rejectFinished(new DOMException('Aborted', 'AbortError'));
          oncancel?.();
        }
      } as unknown as Animation;
      handles.push(record);
      return animation;
    };

    const origGetComputedStyle = window.getComputedStyle;
    vi.spyOn(window, 'getComputedStyle').mockImplementation((el: Element) => {
      if (el instanceof HTMLElement && el.dataset.testid === 'right-panel-slide') {
        return { transform: 'matrix(1, 0, 0, 1, 180, 0)' } as CSSStyleDeclaration;
      }
      if (el instanceof HTMLElement && el.dataset.testid === 'session-main-content') {
        return { transform: 'matrix(1, 0, 0, 1, -90, 0)' } as CSSStyleDeclaration;
      }
      return origGetComputedStyle(el);
    });

    const view = setup({ open: false }, 1000);
    await view.rerender({ open: true, panels: [panel], activeId: panel.id, children });
    const first = handles.slice(-2);
    expect(first.length).toBe(2);

    await view.rerender({ open: false, panels: [panel], activeId: panel.id, children });
    expect(first[0].cancelled).toBe(true);
    expect(first[1].cancelled).toBe(true);
    const reverse = handles.slice(-2);
    expect(reverse[0].keyframes).toEqual([{ transform: 'translateX(180px)' }, { transform: 'translateX(420px)' }]);
    expect(reverse[1].keyframes).toEqual([{ transform: 'translateX(-90px)' }, { transform: 'translateX(0px)' }]);

    await view.rerender({ open: true, panels: [panel], activeId: panel.id, children });
    const dragBatch = handles.slice(-2);
    expect(reverse[0].cancelled).toBe(true);
    await fireEvent.pointerDown(screen.getByRole('separator'), {
      clientX: 999, clientY: 400, button: 0, isPrimary: true, pointerId: 1, pointerType: 'mouse'
    });
    expect(dragBatch[0].cancelled).toBe(true);
    await waitFor(() => expect(panelPct(screen.getByTestId('right-panel'))).toBeCloseTo(42, 1));

    await view.rerender({ open: false, panels: [panel], activeId: panel.id, children });
    const compactBatch = handles.slice(-2);
    expect(compactBatch.length).toBe(2);
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 800 });
    await fireEvent(window, new Event('resize'));
    expect(compactBatch[0].cancelled).toBe(true);
    await waitFor(() => expect(screen.queryByTestId('right-panel')).toBeNull());
    vi.restoreAllMocks();
  });

  it('settles desktop right panel synchronously under reduced motion', async () => {
    const handles: unknown[] = [];
    Element.prototype.animate = function () {
      handles.push(true);
      return { playState: 'finished', onfinish: null, oncancel: null, finished: Promise.resolve({} as Animation), cancel() {} } as unknown as Animation;
    };
    const origMatchMedia = window.matchMedia;
    window.matchMedia = vi.fn().mockImplementation((q: string) => ({
      matches: q.includes('prefers-reduced-motion'),
      media: q,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false
    }));
    try {
      const view = setup({ open: false }, 1000);
      await view.rerender({ open: true, panels: [panel], activeId: panel.id, children });
      expect(handles.length).toBe(0);
      expect(panelPct(screen.getByTestId('right-panel'))).toBeCloseTo(42, 1);
      await view.rerender({ open: false, panels: [panel], activeId: panel.id, children });
      expect(handles.length).toBe(0);
      expect(screen.queryByTestId('right-panel')).toBeNull();
    } finally {
      window.matchMedia = origMatchMedia;
    }
  });

  it('remounts the plugin when projectId changes', async () => {
    const mount = mockPluginMount();
    const view = setup({ open: false, panels: [mobilePlugin], activeId: mobilePlugin.id, projectId: 'p1' }, 390);
    await fireEvent.click(screen.getByRole('radio', { name: 'Editor' }));
    await waitFor(() => expect(mount.count()).toBe(1));
    await view.rerender({ open: true, panels: [mobilePlugin], activeId: mobilePlugin.id, projectId: 'p2', children });
    await waitFor(() => expect(mount.count()).toBe(2));
  });
  it('passes sessionId and projectId to built-in panel components', () => {
    let seen: { sessionId: string; projectId: string } | null = null;
    const Probe = ((_anchor: unknown, props: { sessionId: string; projectId: string }) => {
      seen = { sessionId: props.sessionId, projectId: props.projectId };
    }) as unknown as RightPanelItem['component'];
    setup({ panels: [{ ...panel, component: Probe }], activeId: panel.id, sessionId: 's1', projectId: 'p1' });
    expect(seen).toEqual({ sessionId: 's1', projectId: 'p1' });
  });

  it('lets a built-in panel handle Back before returning to the hub', async () => {
    let register: ((handler: (() => boolean) | null) => void) | null = null;
    const Probe = ((_anchor: unknown, props: { registerback?: (handler: (() => boolean) | null) => void }) => {
      register = props.registerback ?? null;
    }) as unknown as RightPanelItem['component'];
    const probePanel: RightPanelItem = { ...panel, component: Probe };
    setup({ panels: [probePanel], activeId: probePanel.id, sessionId: 's1', projectId: 'p1' });
    expect(register).toBeTypeOf('function');
    register!(() => true);
    await fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
    expect(screen.getByTestId('right-panel').textContent).toContain('Demo Inspector');
    register!(() => false);
    await fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('navigation', { name: 'Menu' })).toBeTruthy();
  });

  it('hides the mobile header Reload button for a built-in component panel', () => {
    const flagged: RightPanelItem = { ...panel, mobile: 'tab' };
    setup({ open: true, panels: [flagged], activeId: flagged.id }, 390);
    expect(screen.getByTitle('Close panel')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Reload panel' })).toBeNull();
  });

  it('keeps Docs out of the phone tab bar', () => {
    const docs = resolveSlot('session.rightPanel').find((item) => item.id === 'docs');
    expect(docs).toBeTruthy();
    setup({ open: false, panels: [docs!], activeId: docs!.id, sessionId: 's1', projectId: 'p1' }, 390);
    expect(screen.queryByRole('radiogroup', { name: 'Session and panels' })).toBeNull();
  });
  it('registers its back handler with registerback', async () => {
    let handler: (() => void) | null = null;
    setup({ registerback: (next: (() => void) | null) => { handler = next; }, sessionId: 's1', projectId: 'p1' });
    expect(handler).toBeTypeOf('function');
    handler!();
    await waitFor(() => expect(screen.getByRole('navigation', { name: 'Menu' })).toBeTruthy());
  });

  it('keeps the Docs header with Back on compact screens', () => {
    const docs = resolveSlot('session.rightPanel').find((item) => item.id === 'docs')!;
    const stub: RightPanelItem = { ...docs, component: RetryRow };
    setup({ open: true, panels: [stub], activeId: stub.id, sessionId: 's1', projectId: 'p1' }, 390);
    const header = screen.getByTestId('right-panel').querySelector('header');
    expect(header).toBeTruthy();
    expect(within(header!).getByRole('button', { name: 'Back' })).toBeTruthy();
  });

  it('keeps the Docs header with Back on desktop', () => {
    const docs = resolveSlot('session.rightPanel').find((item) => item.id === 'docs')!;
    const stub: RightPanelItem = { ...docs, component: RetryRow };
    setup({ open: true, panels: [stub], activeId: stub.id, sessionId: 's1', projectId: 'p1' }, 1000);
    const panelEl = screen.getByTestId('right-panel');
    const header = panelEl.querySelector('header');
    expect(header).toBeTruthy();
    expect(within(header!).getByRole('button', { name: 'Back' })).toBeTruthy();
    expect(header!.textContent).toContain('Docs');
  });

  it('remounts a built-in panel component when sessionId or projectId changes', async () => {
    let mounts = 0;
    const seen: { sessionId: string; projectId: string }[] = [];
    const Probe = ((_anchor: unknown, props: { sessionId: string; projectId: string }) => {
      mounts += 1;
      seen.push({ sessionId: props.sessionId, projectId: props.projectId });
    }) as unknown as RightPanelItem['component'];
    const probePanel: RightPanelItem = { ...panel, component: Probe };
    const view = setup({ panels: [probePanel], activeId: probePanel.id, sessionId: 's1', projectId: 'p1' });
    expect(mounts).toBe(1);
    await view.rerender({ open: true, panels: [probePanel], activeId: probePanel.id, sessionId: 's2', projectId: 'p1', children });
    expect(mounts).toBe(2);
    await view.rerender({ open: true, panels: [probePanel], activeId: probePanel.id, sessionId: 's2', projectId: 'p2', children });
    expect(mounts).toBe(3);
    expect(seen).toEqual([
      { sessionId: 's1', projectId: 'p1' },
      { sessionId: 's2', projectId: 'p1' },
      { sessionId: 's2', projectId: 'p2' }
    ]);
  });
  it('opens wickslate Editor and forwards a board request once ready', async () => {
    const wickslate: RightPanelItem = {
      id: 'wickslate',
      pluginId: 'wickslate',
      externalPluginId: 'wickslate',
      entry: 'ui/entry.js',
      order: 30,
      title: 'Editor',
      icon: 'layout',
      frameless: true
    };
    let resolveMount!: (handle: { unmount: () => void }) => void;
    runtimeMocks.mountExternalPlugin.mockImplementation(() => new Promise((resolve) => { resolveMount = resolve; }));
    const request = { projectId: 'p1', page: 'issue-openui', board: '01-issue-preview' };
    const forwarded = vi.fn();
    const listener = (event: Event) => {
      if ((event as CustomEvent).detail !== request) forwarded(event);
    };
    window.addEventListener('wick:open-wickslate', listener);
    try {
      setup({ open: false, panels: [panel, wickslate], activeId: null, sessionId: 's1', projectId: 'p1' });
      window.dispatchEvent(new CustomEvent('wick:open-wickslate', { detail: request }));
      await waitFor(() => expect(runtimeMocks.mountExternalPlugin).toHaveBeenCalledTimes(1));
      expect(screen.getByTestId('right-panel')).toBeTruthy();
      expect(forwarded).not.toHaveBeenCalled();
      resolveMount({ unmount: vi.fn() });
      await waitFor(() => expect(forwarded).toHaveBeenCalledTimes(1));
      expect(forwarded.mock.calls[0][0].detail).toEqual(request);
      await Promise.resolve();
      expect(forwarded).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener('wick:open-wickslate', listener);
    }
  });

  it('does not duplicate an open request when wickslate Editor is already mounted', async () => {
    const wickslate: RightPanelItem = {
      id: 'wickslate',
      pluginId: 'wickslate',
      externalPluginId: 'wickslate',
      entry: 'ui/entry.js',
      order: 30,
      title: 'Editor',
      icon: 'layout',
      frameless: true
    };
    mockPluginMount();
    setup({ open: true, panels: [panel, wickslate], activeId: wickslate.id, sessionId: 's1', projectId: 'p1' });
    await waitFor(() => expect(runtimeMocks.mountExternalPlugin).toHaveBeenCalledTimes(1));
    await Promise.resolve();
    const seen: unknown[] = [];
    const listener = (event: Event) => seen.push((event as CustomEvent).detail);
    window.addEventListener('wick:open-wickslate', listener);
    try {
      const other = { projectId: 'p2', page: 'issue-openui', board: 'other' };
      const request = { projectId: 'p1', page: 'issue-openui', board: '02-code-diff' };
      window.dispatchEvent(new CustomEvent('wick:open-wickslate', { detail: other }));
      window.dispatchEvent(new CustomEvent('wick:open-wickslate', { detail: request }));
      expect(seen).toEqual([other, request]);
    } finally {
      window.removeEventListener('wick:open-wickslate', listener);
    }
  });
  it('keeps a built-in panel back handler across the 900px breakpoint', async () => {
    let handled = 0;
    let cleanups = 0;
    const Probe = ((_anchor: unknown, props: { registerback?: (handler: (() => boolean) | null) => void }) => {
      props.registerback?.(() => {
        handled += 1;
        return true;
      });
      onDestroy(() => {
        cleanups += 1;
        props.registerback?.(null);
      });
    }) as unknown as RightPanelItem['component'];
    const probePanel: RightPanelItem = { ...panel, component: Probe };
    setup({ panels: [probePanel], activeId: probePanel.id, sessionId: 's1', projectId: 'p1' }, 390);
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 1000 });
    await fireEvent(window, new Event('resize'));
    await waitFor(() => expect(cleanups).toBe(1));
    await fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(handled).toBe(1);
    expect(screen.queryByRole('navigation', { name: 'Menu' })).toBeNull();
  });
});

it('forwards provider and working into the mobile SessionHub quota row', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.usage', kind: 'builtin', enabled: true, devMode: false, active: true,
    state: 'running', generation: 0, error: null, manifest: null
  }];
  const usage = vi.spyOn(api, 'providerUsage').mockResolvedValue({
    windows: [{ label: '5-hour', usedPercent: 42, resetsAt: null }]
  } as never);
  setup({ open: true, panels: [mobilePlugin], activeId: 'core.hub', sessionId: 's1', projectId: 'p1', provider: 'claude', working: true }, 390);
  const row = await screen.findByRole('button', { name: 'Quota windows' });
  expect(usage).toHaveBeenCalledWith('claude');
  expect(row.textContent).toContain('42%');
  expect(row.closest('.sm\\:hidden')).toBeTruthy();
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});
