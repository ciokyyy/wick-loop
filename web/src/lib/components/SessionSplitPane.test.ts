import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import RetryRow from './RetryRow.svelte';
import SessionSplitPane from './SessionSplitPane.svelte';
import type { RightPanelItem } from '$lib/plugins/types';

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

function setup(extra: Record<string, unknown> = {}) {
  Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 1200 });
  return render(SessionSplitPane, {
    open: true,
    panels: [panel],
    activeId: panel.id,
    children,
    ...extra
  });
}

afterEach(() => {
  localStorage.clear();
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
    await fireEvent.pointerUp(screen.getByRole('option', { name: 'Second Panel', hidden: true }));
    expect(screen.getByTestId('right-panel').textContent).toContain('Second Panel');
    expect(view.container.querySelectorAll('[data-testid="retry-row"]').length).toBe(1);
  });

  it('clamps pointer drag and keyboard resize to bounds and persists width', async () => {
    const view = setup();
    const container = view.container.querySelector('[data-testid="session-split"]') as HTMLElement;
    container.getBoundingClientRect = () => rect(1000);
    const separator = screen.getByRole('separator');
    const right = screen.getByTestId('right-panel') as HTMLElement;
    expect(right.style.width).toBe('420px');
    await fireEvent.pointerDown(separator, { clientX: 700, button: 0 });
    await fireEvent.pointerMove(window, { clientX: 50 });
    expect(right.style.width).toBe('600px');
    expect(localStorage.getItem('wick:right-panel-width')).toBe('600');
    await fireEvent.pointerUp(window);
    await fireEvent.pointerDown(separator, { clientX: 300, button: 0 });
    await fireEvent.pointerMove(window, { clientX: 900 });
    expect(right.style.width).toBe('320px');
    expect(localStorage.getItem('wick:right-panel-width')).toBe('320');
    await fireEvent.pointerUp(window);
    await fireEvent.keyDown(separator, { key: 'ArrowLeft' });
    expect(right.style.width).toBe('340px');
    for (let i = 0; i < 30; i += 1) await fireEvent.keyDown(separator, { key: 'ArrowLeft' });
    expect(right.style.width).toBe('600px');
    expect(localStorage.getItem('wick:right-panel-width')).toBe('600');
    for (let i = 0; i < 30; i += 1) await fireEvent.keyDown(separator, { key: 'ArrowRight' });
    expect(right.style.width).toBe('320px');
    expect(localStorage.getItem('wick:right-panel-width')).toBe('320');
  });

  it('closes on Escape and invokes the close callback', async () => {
    const onclose = vi.fn();
    setup({ onclose });
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByTestId('right-panel')).toBeNull();
    expect(onclose).toHaveBeenCalledWith('core');
  });

  it('opens as a compact slide-over drawer and closes from the backdrop', async () => {
    Object.defineProperty(window, 'innerWidth', { writable: true, configurable: true, value: 800 });
    render(SessionSplitPane, { open: true, panels: [panel], activeId: panel.id, children });
    expect(screen.getByTestId('right-panel')).toBeTruthy();
    expect(screen.queryByRole('separator')).toBeNull();
    await fireEvent.click(screen.getByLabelText('Close panel backdrop'));
    expect(screen.queryByTestId('right-panel')).toBeNull();
  });

  it('applies the panel default width and invokes reload', async () => {
    const onreload = vi.fn();
    setup({ panels: [{ ...panel, defaultWidth: 380 }], onreload });
    await waitFor(() =>
      expect((screen.getByTestId('right-panel') as HTMLElement).style.width).toBe('380px')
    );
    await fireEvent.click(screen.getByTitle('Reload panel'));
    expect(onreload).toHaveBeenCalledWith('core');
  });
});
