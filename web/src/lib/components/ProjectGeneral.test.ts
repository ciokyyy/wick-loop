import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import { call } from '$lib/api/client';
import ProjectGeneral from './ProjectGeneral.svelte';

vi.mock('$lib/api', () => ({ api: { updateProject: vi.fn(), listModels: vi.fn(async () => []) } }));
vi.mock('$lib/api/client', () => ({ call: vi.fn() }));

const project = { id: 'p', name: 'Pi', root: '/p', tools: [] };

it('saves edited fields and follows the Project the server returns', async () => {
  vi.mocked(api.updateProject).mockResolvedValue({ ...project, name: 'Renamed', root: '/home/you/p' });
  const onupdate = vi.fn();
  const view = render(ProjectGeneral, { project, onupdate });
  await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'Renamed' } });
  const root = screen.getByLabelText('Root folder') as HTMLInputElement;
  await fireEvent.input(root, { target: { value: '~/p' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
  expect(api.updateProject).toHaveBeenCalledWith('p', { name: 'Renamed', root: '~/p' });
  expect(onupdate).toHaveBeenCalledWith(expect.objectContaining({ name: 'Renamed', root: '/home/you/p' }));
  expect(root.value).toBe('/home/you/p');
  await view.rerender({ project: { ...project, name: 'Renamed', root: '/home/you/p' }, onupdate });
  expect(screen.queryByText('Unsaved changes')).toBeNull();
});

it('shows a refused root under the root field', async () => {
  vi.mocked(api.updateProject).mockRejectedValue(new Error('Folder not found'));
  render(ProjectGeneral, { project, onupdate: vi.fn() });
  await fireEvent.input(screen.getByLabelText('Root folder'), { target: { value: '/missing' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
  expect(await screen.findByText('Folder not found')).toBeTruthy();
});

it('asks for the Project name before deleting and shows root and Session count', async () => {
  const ondelete = vi.fn(async () => {});
  render(ProjectGeneral, { project, onupdate: vi.fn(), ondelete, sessionCount: 3 });
  await fireEvent.click(screen.getByRole('button', { name: 'Delete project…' }));
  expect(screen.getByText(/\/p/)).toBeTruthy();
  expect(screen.getByText(/3 Sessions\./)).toBeTruthy();
  const confirm = screen.getByRole('button', { name: 'Delete' }) as HTMLButtonElement;
  expect(confirm.disabled).toBe(true);
  await fireEvent.input(screen.getByLabelText('Project name'), { target: { value: 'Pi' } });
  expect(confirm.disabled).toBe(false);
  await fireEvent.click(confirm);
  expect(ondelete).toHaveBeenCalledWith(project);
});

it('keeps the dialog open with the server error when the delete is refused', async () => {
  const ondelete = vi.fn(async () => {
    throw new Error('409 Stop its running Sessions first');
  });
  render(ProjectGeneral, { project, onupdate: vi.fn(), ondelete, sessionCount: 1 });
  await fireEvent.click(screen.getByRole('button', { name: 'Delete project…' }));
  await fireEvent.input(screen.getByLabelText('Project name'), { target: { value: 'Pi' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
  expect(await screen.findByText('409 Stop its running Sessions first')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Delete' })).toBeTruthy();
});

it('shows the inherited model default and a disabled Reset to Global button', () => {
  render(ProjectGeneral, { project, onupdate: vi.fn() });
  expect(screen.getByText('Inherits Global default')).toBeTruthy();
  expect(screen.getByLabelText('Show project model options')).toBeTruthy();
  expect(screen.getByLabelText('Reasoning effort')).toBeTruthy();
  const reset = screen.getByRole('button', { name: 'Reset to Global' }) as HTMLButtonElement;
  expect(reset.disabled).toBe(true);
});

it('resets a Local model override to Global with empty PATCH fields', async () => {
  const overridden = { ...project, defaultModel: 'openai/gpt-5', defaultReasoningEffort: 'high' };
  vi.mocked(call).mockResolvedValue({ ...overridden, defaultModel: '', defaultReasoningEffort: '' } as never);
  const onupdate = vi.fn();
  render(ProjectGeneral, { project: overridden, onupdate });
  expect(screen.getByText('Overrides Global')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Reset to Global' }));
  expect(call).toHaveBeenCalledWith('patch', '/api/projects/{id}', {
    path: { id: 'p' },
    json: { defaultModel: '', defaultReasoningEffort: '' }
  });
  expect(onupdate).toHaveBeenCalledWith(expect.objectContaining({ defaultModel: '', defaultReasoningEffort: '' }));
  expect(await screen.findByText('Inherits Global default')).toBeTruthy();
});
