import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import { pluginStore } from '$lib/plugins/store.svelte';
import Skills from './Skills.svelte';

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.restoreAllMocks();
});

it('groups by scope and opens the Skill the row names', async () => {
  vi.spyOn(api, 'listSkills').mockResolvedValue([
    { name: 'web-ui', description: 'SvelteKit work', project: true, origin: 'agent', path: '/p/.agents/skills/web-ui/SKILL.md' },
    { name: 'research', description: 'Sources', project: false, origin: 'human', path: '/g/research/SKILL.md' }
  ]);
  const onopen = vi.fn();
  render(Skills, { projectId: 'p', onopen });
  expect(await screen.findByText('This project (1)')).toBeTruthy();
  expect(screen.queryByRole('region', { name: 'This project' })).toBeNull();
  expect(screen.queryByRole('region', { name: 'Global' })).toBeNull();
  expect(screen.getByText('Global (1)')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: /research/ }));
  expect(onopen).toHaveBeenCalledWith('research');
});

it('narrows the list by text and by origin pill', async () => {
  vi.spyOn(api, 'listSkills').mockResolvedValue([
    { name: 'web-ui', description: 'SvelteKit work', project: true, origin: 'agent', path: '/p/.agents/skills/web-ui/SKILL.md' },
    { name: 'research', description: 'Sources', project: false, origin: 'human', path: '/g/research/SKILL.md' }
  ]);
  render(Skills, { projectId: 'p', onopen: vi.fn() });
  expect(await screen.findByText('This project (1)')).toBeTruthy();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search skills' }), { target: { value: 'source' } });
  expect(screen.getByText('Global (1)')).toBeTruthy();
  expect(screen.getByText('This project (0)')).toBeTruthy();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search skills' }), { target: { value: '' } });
  await fireEvent.click(screen.getByRole('radio', { name: 'human' }));
  expect(screen.getByText('Global (1)')).toBeTruthy();
  expect(screen.getByText('This project (0)')).toBeTruthy();
  expect(screen.queryByText('web-ui')).toBeNull();
  expect(screen.getByRole('radio', { name: 'human' }).getAttribute('aria-checked')).toBe('true');
});

it('skips the fetch and shows no error when plugin.skills is disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [{
    id: 'plugin.skills', kind: 'builtin', enabled: false, devMode: false, active: false,
    state: 'disabled', generation: 0, error: null, manifest: null
  }];
  const listSkills = vi.spyOn(api, 'listSkills');
  render(Skills, { projectId: 'p', onopen: vi.fn() });
  await Promise.resolve();
  expect(listSkills).not.toHaveBeenCalled();
  expect(screen.queryByText(/404|failed/i)).toBeNull();
  expect(screen.getByText('No skills here')).toBeTruthy();
  expect(document.querySelector('[data-empty-state] svg')).toBeTruthy();
});

it('shows a matched skeleton until skills resolve, not count-zero empty groups', async () => {
  let resolveSkills!: (skills: Awaited<ReturnType<typeof api.listSkills>>) => void;
  vi.spyOn(api, 'listSkills').mockReturnValue(new Promise((resolve) => { resolveSkills = resolve; }));
  render(Skills, { projectId: 'p', onopen: vi.fn() });
  expect(screen.getByRole('status', { name: 'Loading skills' })).toBeTruthy();
  expect(screen.queryByText('This project (0)')).toBeNull();
  expect(screen.queryByText('Global (0)')).toBeNull();
  expect(screen.queryByText('No skills here')).toBeNull();
  resolveSkills([{ name: 'web-ui', description: 'SvelteKit work', project: true, origin: 'agent', path: '/p/.agents/skills/web-ui/SKILL.md' }]);
  expect(await screen.findByText('This project (1)')).toBeTruthy();
  expect(screen.queryByRole('status', { name: 'Loading skills' })).toBeNull();
});

it('explains a filtered empty list and clears filters', async () => {
  vi.spyOn(api, 'listSkills').mockResolvedValue([
    { name: 'web-ui', description: 'SvelteKit work', project: true, origin: 'agent', path: '/p/.agents/skills/web-ui/SKILL.md' }
  ]);
  render(Skills, { projectId: 'p', onopen: vi.fn() });
  expect(await screen.findByText('This project (1)')).toBeTruthy();
  await fireEvent.input(screen.getByRole('textbox', { name: 'Search skills' }), { target: { value: 'zzz' } });
  const title = screen.getByText('No skills match');
  expect(title.closest('[data-empty-state]')?.querySelector('svg')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
  expect((screen.getByRole('textbox', { name: 'Search skills' }) as HTMLInputElement).value).toBe('');
  expect(screen.getByText('This project (1)')).toBeTruthy();
});

it('hides false empty states when skills fail to load', async () => {
  vi.spyOn(api, 'listSkills').mockRejectedValue(new Error('skills unavailable'));
  render(Skills, { projectId: 'p', onopen: vi.fn() });
  expect(await screen.findByRole('alert')).toBeTruthy();
  expect(screen.queryByText('No skills here')).toBeNull();
  expect(screen.queryByText('No skills match')).toBeNull();
});
