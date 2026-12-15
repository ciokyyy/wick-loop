import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { expect, it } from 'vitest';
import { hideSlotItem, registerSlotItem, replaceSlotItem } from '$lib/plugins/slots.svelte';
import SettingsShell from './SettingsShell.svelte';

const project = { id: 'p', name: 'Pi', root: '/p', tools: [] };

it('wears the Project scope, its five tabs and a Global twin', () => {
  render(SettingsShell, { scope: 'project', project, tab: 'env' });
  expect(screen.getByRole('tablist').getAttribute('aria-label')).toBe('Project settings');
  expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
    'General',
    'Rules',
    'MCP tools',
    'Env',
    'Skills'
  ]);
  expect(screen.getByRole('tab', { name: 'Env' }).getAttribute('aria-selected')).toBe('true');
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.textContent).toContain('Project · Pi');
  expect(scope.querySelector('a[aria-current="page"]')?.textContent?.trim()).toBe('Project · Pi');
  expect(scope.querySelector('a[href="/settings"]')?.getAttribute('aria-current')).toBeNull();
});

it('switches to the Global scope with the same grammar and its own routes', () => {
  render(SettingsShell, { scope: 'global', tab: 'usage' });
  expect(screen.getByRole('tablist').getAttribute('aria-label')).toBe('Global settings');
  expect(screen.getAllByRole('tab').map((tab) => [tab.textContent?.trim(), tab.getAttribute('href')])).toEqual([
    ['Preferences', '/settings'],
    ['Providers', '/providers'],
    ['Usage', '/usage'],
    ['Status', '/status'],
    ['Plugins', '/plugins']
  ]);
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.querySelectorAll('a')).toHaveLength(1);
});

it('reacts to tab slot additions, hides and replacements', () => {
  const added = registerSlotItem('settings.tabs', {
    id: 'core.settings.reports', pluginId: 'core', order: 45, tabId: 'reports', label: 'Reports', href: '/reports'
  });
  const hidden = hideSlotItem('settings.tabs', 'core', 'core.settings.providers');
  const replaced = replaceSlotItem('settings.tabs', 'core', 'core.settings.status', {
    id: 'core.settings.status', pluginId: 'core', order: 40, tabId: 'status', label: 'Health', href: '/status'
  });
  try {
    render(SettingsShell, { scope: 'global', tab: 'usage' });
    flushSync();
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
      'Preferences', 'Usage', 'Health', 'Reports', 'Plugins'
    ]);
    expect(screen.getByRole('tab', { name: 'Health' }).getAttribute('href')).toBe('/status');
  } finally {
    replaced();
    hidden();
    added();
  }
  flushSync();
  expect(screen.getByRole('tab', { name: 'Providers' })).toBeTruthy();
  expect(screen.queryByRole('tab', { name: 'Reports' })).toBeNull();
});
