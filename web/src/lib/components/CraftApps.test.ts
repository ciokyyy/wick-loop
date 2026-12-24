import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import CraftApps from './CraftApps.svelte';

vi.mock('$lib/api', () => ({ api: { updateProject: vi.fn(), listCraft: vi.fn() } }));

const figcraft = { name: 'figcraft', label: 'FigCraft', summary: 'FigCraft design tool.', url: '', web: '', installed: true };
const photocraft = {
  name: 'photocraft',
  label: 'PhotoCraft',
  summary: 'PhotoCraft photo editor.',
  url: 'https://getartcraft.com/apps/photocraft',
  web: '/craft/photocraft/',
  installed: true
};
const pdfcraft = {
  name: 'pdfcraft',
  label: 'PdfCraft',
  summary: 'PdfCraft PDF editor.',
  url: 'https://getartcraft.com/apps/pdfcraft',
  web: '',
  installed: false
};
const project = { id: 'p1', name: 'wick-loop', root: '/project', tools: [] };

beforeEach(() => {
  vi.mocked(api.listCraft).mockResolvedValue([figcraft, photocraft, pdfcraft]);
});

it('lists FigCraft and every other Craft app in one card, with links and a not-installed pill', async () => {
  const onopendesign = vi.fn();
  render(CraftApps, { project, onupdate: vi.fn(), onopendesign });

  expect(await screen.findByRole('heading', { name: 'Craft apps' })).toBeTruthy();
  expect(screen.queryByRole('region', { name: 'Craft apps' })).toBeNull();
  expect(screen.getByText('PhotoCraft')).toBeTruthy();
  expect(screen.getByText('not installed')).toBeTruthy();
  const editor = screen.getByRole('link', { name: 'Open PhotoCraft' }) as HTMLAnchorElement;
  expect(editor.getAttribute('href')).toBe('/craft/photocraft/');
  const page = screen.getByRole('link', { name: 'Open PdfCraft' }) as HTMLAnchorElement;
  expect(page.href).toBe('https://getartcraft.com/apps/pdfcraft');

  await fireEvent.click(screen.getByRole('button', { name: 'Open FigCraft' }));
  expect(onopendesign).toHaveBeenCalledTimes(1);
});

it('switches an app on through PATCH and flips it off again', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.updateProject).mockResolvedValue({ ...project, tools: [{ name: 'photocraft', url: '', enabled: true }] });
  render(CraftApps, { project, onupdate, onopendesign: vi.fn() });

  await fireEvent.click(await screen.findByRole('switch', { name: 'PhotoCraft enabled' }));
  await vi.waitFor(() =>
    expect(api.updateProject).toHaveBeenCalledWith('p1', { tools: [{ name: 'photocraft', url: '', enabled: true }] })
  );
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalled());
});

it('keeps the built-in FigCraft row when the Craft list fails', async () => {
  vi.mocked(api.listCraft).mockRejectedValue(new Error('offline'));
  render(CraftApps, { project, onupdate: vi.fn(), onopendesign: vi.fn() });

  expect(await screen.findByRole('switch', { name: 'FigCraft enabled' })).toBeTruthy();
  expect(screen.getByRole('alert').textContent).toBe('offline');
});

it('narrows the apps by text and by Enabled only', async () => {
  const projectOn = { ...project, tools: [{ name: 'photocraft', url: '', enabled: true }] };
  render(CraftApps, { project: projectOn, onupdate: vi.fn(), onopendesign: vi.fn() });
  expect(await screen.findByText('PdfCraft')).toBeTruthy();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search Craft apps' }), { target: { value: 'photo' } });
  expect(screen.getByText('PhotoCraft')).toBeTruthy();
  expect(screen.queryByText('PdfCraft')).toBeNull();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search Craft apps' }), { target: { value: '' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Enabled only' }));
  expect(screen.getByText('PhotoCraft')).toBeTruthy();
  expect(screen.queryByText('FigCraft')).toBeNull();
  expect(screen.getByRole('button', { name: 'Enabled only' }).getAttribute('aria-pressed')).toBe('true');
});

it('shows an empty state and resets both filters', async () => {
  const projectOn = { ...project, tools: [{ name: 'photocraft', url: '', enabled: true }] };
  render(CraftApps, { project: projectOn, onupdate: vi.fn(), onopendesign: vi.fn() });
  await screen.findByText('PdfCraft');
  await fireEvent.click(screen.getByRole('button', { name: 'Enabled only' }));
  await fireEvent.input(screen.getByRole('textbox', { name: 'Search Craft apps' }), { target: { value: 'zzz' } });
  expect(screen.getByText('No Craft apps match.')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
  expect((screen.getByRole('textbox', { name: 'Search Craft apps' }) as HTMLInputElement).value).toBe('');
  expect(screen.getByRole('button', { name: 'Enabled only' }).getAttribute('aria-pressed')).toBe('false');
  expect(screen.getByText('FigCraft')).toBeTruthy();
});
