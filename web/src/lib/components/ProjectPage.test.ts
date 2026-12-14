import { render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { expect, it, vi } from 'vitest';
import ProjectPage from './ProjectPage.svelte';

vi.mock('$lib/api', () => ({ api: { listSkills: vi.fn(async () => []), getProjectRules: vi.fn(async () => ({ text: '' })) } }));

const project = { id: 'p', name: 'Pi', root: '/p', tools: [] };

it('renders the five Project settings tabs and marks the one the URL names', async () => {
  render(ProjectPage, { project, tab: 'rules' });
  expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
    'General',
    'Rules',
    'MCP tools',
    'Env',
    'Skills'
  ]);
  expect(screen.getByRole('tab', { name: 'Rules' }).getAttribute('aria-selected')).toBe('true');
  expect(screen.getByRole('tab', { name: 'General' }).getAttribute('href')).toBe('/p/p/project/general');
  expect(await screen.findByLabelText('Project rules')).toBeTruthy();
});

it('shows the Skills view on the Skills tab', async () => {
  render(ProjectPage, { project, tab: 'skills' });
  expect(await screen.findByText('This project (0)')).toBeTruthy();
});

it('puts the Session list on the Sessions tab without a settings tab bar', () => {
  const children = createRawSnippet(() => ({ render: () => '<p>the session list</p>' }));
  render(ProjectPage, { project, tab: 'sessions', children });
  expect(screen.getByText('the session list')).toBeTruthy();
  expect(screen.queryByRole('tab')).toBeNull();
});

it('offers a way back to Sessions and a Project/Global scope switch', () => {
  render(ProjectPage, { project, tab: 'general' });
  expect(screen.getByLabelText('Back to Sessions').getAttribute('href')).toBe('/p/p/project/sessions');
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.querySelector('a[aria-current="page"]')?.textContent?.trim()).toBe('Project · Pi');
  expect(scope.querySelectorAll('a')[1]?.getAttribute('href')).toBe('/settings');
});

it('keeps every tab a 36px-wide, 40px-tall target and fades the strip at its right edge', () => {
  render(ProjectPage, { project, tab: 'general' });
  const env = screen.getByRole('tab', { name: 'Env' });
  expect(env.className).toContain('min-w-9');
  expect(env.className).toContain('min-h-10');
  expect(env.className).toContain('justify-center');
  const strip = screen.getByRole('tablist');
  expect(strip.className).toContain('overflow-x-auto');
  expect(strip.className).toContain('mask-image');
});
