import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Model } from '$lib/api/types';
import SessionDialog from './SessionDialog.svelte';

const model = (id: string, efforts: string[], image_input = true): Model => ({
  id, label: id, provider: 'pi', kind: 'chat', efforts, image_input,
  context_window: 200000, source: 'pi', stale: false, updated_at: 0
});
const models = [model('one', ['low', 'high']), model('two', ['off', 'xhigh', 'max'], false)];
const props = { open: true, models, model: 'one', thoughtLevel: 'high', onapply: vi.fn() };

describe('Session dialog', () => {
  it('changes reasoning choices with the selected model and submits only a supported effort', async () => {
    const onapply = vi.fn();
    render(SessionDialog, { ...props, onapply });
    await fireEvent.click(screen.getByRole('button', { name: /two/ }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'high' })).toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'max' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    expect(onapply).toHaveBeenCalledWith({ model: 'two', thoughtLevel: 'max' });
  });

  it('shows provider totals separately from the estimated context categories', async () => {
    render(SessionDialog, { ...props, tab: 'context', used: 12000, size: 200000,
      breakdown: { system: 100, toolDefinitions: 200, toolCalls: 300, toolResults: 400,
        compression: 500, conversation: 600, images: 0, estimatedTokens: 2100, imageCount: 2 } });
    expect(await screen.findByText('System')).toBeTruthy();
    expect(screen.getByText('Tool definitions')).toBeTruthy();
    expect(screen.getByText('Tool results')).toBeTruthy();
    expect(screen.getByText('Compression')).toBeTruthy();
    expect(screen.getByText('Reported input')).toBeTruthy();
    expect(screen.getByText(/image token cost is not available/i)).toBeTruthy();
  });

  it('keeps the dialog and the error visible when apply fails', async () => {
    render(SessionDialog, { ...props, onapply: vi.fn().mockRejectedValue(new Error('Model unavailable')) });
    await fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Model unavailable');
    expect(screen.getByRole('dialog')).toBeTruthy();
  });
});

it('switches tabs with the keyboard', async () => {
  render(SessionDialog, props);
  const modelTab = await screen.findByRole('tab', { name: 'Model' });
  modelTab.focus();
  await fireEvent.keyDown(modelTab, { key: 'ArrowRight' });
  expect(screen.getByRole('tab', { name: 'Context' })).toHaveProperty('ariaSelected', 'true');
  expect(screen.getByRole('tabpanel')).toHaveProperty('id', 'session-context-panel');
});
it('docks as a bottom sheet with a grab handle on phones', () => {
  render(SessionDialog, props);
  const sheet = screen.getByRole('dialog');
  expect(sheet.className).toContain('max-sm:bottom-0');
  expect(sheet.className).toContain('max-sm:rounded-t-2xl');
  expect(sheet.className).toContain('max-sm:safe-pb');
});
it('keeps the active panel interactive after a quick tab reversal', async () => {
  const realComputed = window.getComputedStyle.bind(window);
  vi.spyOn(window, 'getComputedStyle').mockImplementation(((el: Element, pseudo?: string | null) => {
    const style = realComputed(el, pseudo ?? undefined);
    if (el !== document.documentElement) return style;
    return new Proxy(style, {
      get(target, prop) {
        if (prop === 'getPropertyValue') {
          return (name: string) => name === '--dur-fast' ? '180ms' : name === '--dur-micro' ? '120ms' : target.getPropertyValue(name);
        }
        const value = Reflect.get(target, prop, target);
        return typeof value === 'function' ? value.bind(target) : value;
      }
    });
  }) as typeof window.getComputedStyle);
  const held: Array<{ finish: () => void }> = [];
  vi.spyOn(Element.prototype, 'animate').mockImplementation(function (_keyframes: unknown, options?: number | KeyframeAnimationOptions) {
    const duration = typeof options === 'number' ? options : Number(options?.duration ?? 0) || 0;
    let cancelled = false;
    let completed = false;
    const animation: Record<string, unknown> & { onfinish: null | (() => void); oncancel: null | (() => void) } = {
      playState: 'running', currentTime: 0, onfinish: null, oncancel: null,
      cancel() { cancelled = true; animation.playState = 'idle'; if (!completed) animation.oncancel?.(); }
    };
    const finish = () => {
      if (cancelled || completed) return;
      completed = true; animation.currentTime = duration; animation.playState = 'finished'; animation.onfinish?.();
    };
    if (!duration) queueMicrotask(finish);
    else held.push({ finish });
    return animation as unknown as Animation;
  } as typeof Element.prototype.animate);
  render(SessionDialog, props);
  const contextTab = await screen.findByRole('tab', { name: 'Context' });
  const modelTab = screen.getByRole('tab', { name: 'Model' });
  contextTab.click();
  await waitFor(() => expect(held.length).toBeGreaterThanOrEqual(2));
  modelTab.click();
  await waitFor(() => expect(held.length).toBeGreaterThan(2));
  held.forEach((animation) => animation.finish());
  await waitFor(() => expect(screen.getAllByRole('tabpanel')).toHaveLength(1));
  const panel = screen.getByRole('tabpanel');
  expect(panel.id).toBe('session-model-panel');
  expect(panel.getAttribute('aria-hidden')).toBeNull();
  expect(panel.style.pointerEvents).not.toBe('none');
  expect(panel.inert).not.toBe(true);
});
