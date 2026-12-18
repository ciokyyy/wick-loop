import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ImageMarker from './ImageMarker.svelte';
import { MAX_BAKED_BYTES } from '$lib/issues';

const calls: unknown[][] = [];

const fakeContext = () => ({
  clearRect: (...args: unknown[]) => calls.push(['clearRect', ...args]),
  drawImage: (...args: unknown[]) => calls.push(['drawImage', ...args]),
  scale: (...args: unknown[]) => calls.push(['scale', ...args]),
  beginPath: () => calls.push(['beginPath']),
  ellipse: (...args: unknown[]) => calls.push(['ellipse', ...args]),
  moveTo: (...args: unknown[]) => calls.push(['moveTo', ...args]),
  lineTo: (...args: unknown[]) => calls.push(['lineTo', ...args]),
  stroke: () => calls.push(['stroke'])
});

let naturalWidth: PropertyDescriptor | undefined;
let naturalHeight: PropertyDescriptor | undefined;
let toBlob: PropertyDescriptor | undefined;
const toBlobMock = vi.fn<(callback: BlobCallback, type?: string) => void>();

const rect = {
  left: 0,
  top: 0,
  width: 500,
  height: 400,
  right: 500,
  bottom: 400,
  x: 0,
  y: 0,
  toJSON: () => ({})
} as DOMRect;

beforeEach(() => {
  calls.length = 0;
  vi.stubGlobal('URL', { createObjectURL: vi.fn(() => 'blob:marker'), revokeObjectURL: vi.fn() });
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => fakeContext() as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, 'getBoundingClientRect').mockReturnValue(rect);
  naturalWidth = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'naturalWidth');
  naturalHeight = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'naturalHeight');
  toBlob = Object.getOwnPropertyDescriptor(HTMLCanvasElement.prototype, 'toBlob');
  Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', { configurable: true, get: () => 1000 });
  Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', { configurable: true, get: () => 800 });
  Object.defineProperty(HTMLCanvasElement.prototype, 'toBlob', { configurable: true, value: toBlobMock });
  toBlobMock.mockReset();
});

afterEach(() => {
  vi.restoreAllMocks();
  if (naturalWidth) Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', naturalWidth);
  if (naturalHeight) Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', naturalHeight);
  if (toBlob) Object.defineProperty(HTMLCanvasElement.prototype, 'toBlob', toBlob);
  else delete (HTMLCanvasElement.prototype as unknown as { toBlob?: unknown }).toBlob;
});

const file = () => new File(['pixels'], 'shot.jpg', { type: 'image/jpeg' });

async function setup(extra: Record<string, unknown> = {}) {
  const onbake = vi.fn();
  const oncancel = vi.fn();
  const view = render(ImageMarker, { file: file(), onbake, oncancel, ...extra });
  await fireEvent.load(screen.getByAltText('shot.jpg'));
  const canvas = view.container.querySelector('canvas')!;
  const fire = (type: string, x: number, y: number) =>
    fireEvent(canvas, new MouseEvent(type, { clientX: x, clientY: y, bubbles: true }));
  return { view, onbake, oncancel, canvas, fire };
}

describe('ImageMarker', () => {
  it('adds one mark from a drag converted to natural pixels and undo removes it', async () => {
    const { fire } = await setup();
    const undo = screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement;
    expect(undo.disabled).toBe(true);
    calls.length = 0;
    await fire('pointerdown', 50, 25);
    await fire('pointermove', 150, 75);
    await fire('pointerup', 150, 75);
    expect(undo.disabled).toBe(false);
    const ellipses = calls.filter((c) => c[0] === 'ellipse');
    expect(ellipses.at(-1)).toEqual(['ellipse', 300, 150, 200, 100, 0, 0, Math.PI * 2]);
    await fireEvent.click(undo);
    expect(undo.disabled).toBe(true);
  });

  it('attaches the picked file unchanged when there are no marks', async () => {
    const { onbake } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Attach' }));
    expect(onbake).toHaveBeenCalledTimes(1);
    const result = onbake.mock.calls[0][0] as { name: string; bytes: File; original?: unknown };
    expect(result.name).toBe('shot.jpg');
    expect(result.bytes.name).toBe('shot.jpg');
    expect(result.original).toBeUndefined();
  });

  it('bakes marked images as png with the original and states a downscaled size', async () => {
    let call = 0;
    toBlobMock.mockImplementation((callback: BlobCallback) => {
      call += 1;
      callback(call === 1 ? ({ size: MAX_BAKED_BYTES + 1 } as Blob) : new Blob(['png'], { type: 'image/png' }));
    });
    const { fire, onbake } = await setup();
    await fire('pointerdown', 50, 25);
    await fire('pointermove', 150, 75);
    await fire('pointerup', 150, 75);
    await fireEvent.click(screen.getByRole('button', { name: 'Attach' }));
    await waitFor(() => expect(onbake).toHaveBeenCalledTimes(1));
    expect(screen.getByText(/downscaled to 750×600/i)).toBeTruthy();
    const result = onbake.mock.calls[0][0] as { name: string; bytes: Blob; original: { name: string; file: File } };
    expect(result.name).toBe('shot.png');
    expect(result.original.name).toBe('shot.jpg');
    expect(result.original.file.name).toBe('shot.jpg');
  });

  it('ignores a zero-size drag and captures the pointer on pointerdown', async () => {
    const { canvas, fire } = await setup();
    const capture = vi.fn();
    Object.defineProperty(canvas, 'setPointerCapture', { value: capture, configurable: true });
    const down = new MouseEvent('pointerdown', { clientX: 50, clientY: 25, bubbles: true });
    Object.defineProperty(down, 'pointerId', { value: 7 });
    await fireEvent(canvas, down);
    await fire('pointerup', 50, 25);
    expect(capture).toHaveBeenCalledWith(7);
    expect((screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement).disabled).toBe(true);
    await fire('pointerdown', 50, 25);
    await fire('pointerup', 51, 25);
    expect((screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('resets marks and natural size when the file changes', async () => {
    const { view, fire, canvas, onbake, oncancel } = await setup();
    await fire('pointerdown', 50, 25);
    await fire('pointermove', 150, 75);
    await fire('pointerup', 150, 75);
    expect((screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement).disabled).toBe(false);
    Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', { configurable: true, get: () => 420 });
    Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', { configurable: true, get: () => 300 });
    calls.length = 0;
    await view.rerender({
      file: new File(['other'], 'other.png', { type: 'image/png' }),
      onbake,
      oncancel
    });
    await fireEvent.load(screen.getByAltText('other.png'));
    expect((screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement).disabled).toBe(true);
    expect(canvas.width).toBe(420);
    expect(canvas.height).toBe(300);
    expect(calls.some((call) => call[0] === 'ellipse')).toBe(false);
  });
});
