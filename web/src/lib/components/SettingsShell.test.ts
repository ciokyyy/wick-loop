import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { expect, it } from 'vitest';
import { hideSlotItem, registerSlotItem, replaceSlotItem } from '$lib/plugins/slots.svelte';
import SettingsShell from './SettingsShell.svelte';

const project = { id: 'p', name: 'Pi', root: '/p', tools: [] };

it('wears the Local scope, its tabs and a Global host twin', () => {
  render(SettingsShell, { scope: 'project', project, tab: 'env' });
  expect(screen.getByRole('tablist').getAttribute('aria-label')).toBe('Project settings');
  expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
    'General',
    'Rules',
    'Tools',
    'Env',
    'Skills'
  ]);
  expect(screen.getByRole('tab', { name: 'Env' }).getAttribute('aria-selected')).toBe('true');
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.textContent).toContain('Local · Pi');
  const active = scope.querySelector('a[aria-current="page"]');
  expect(active?.textContent?.trim()).toBe('Local · Pi');
  expect(active?.className).toContain('bg-surface-3');
  expect(active?.className).toContain('border-border-strong/70');
  expect(active?.className).not.toContain('shadow-[0_0_16px');
  expect(active?.querySelector('span[aria-hidden="true"]')?.className).toContain('bg-brand');
  expect(scope.querySelector('a[href="/settings"]')?.getAttribute('aria-current')).toBeNull();
  expect(screen.queryByLabelText('Back to Sessions')).toBeNull();
});

it('shows Secrets only for an App Project', () => {
  render(SettingsShell, {
    scope: 'project',
    project: { ...project, kind: 'app', appPluginId: 'notes' },
    tab: 'secrets'
  });
  expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
    'General',
    'Rules',
    'Tools',
    'Env',
    'Secrets',
    'Skills'
  ]);
  expect(screen.getByRole('tab', { name: 'Secrets' }).getAttribute('href')).toBe(
    '/p/p/project/secrets'
  );
  expect(screen.getByRole('tab', { name: 'Secrets' }).getAttribute('aria-selected')).toBe('true');
});

it('hides Secrets for a coding Project', () => {
  render(SettingsShell, {
    scope: 'project',
    project: { ...project, kind: 'project' },
    tab: 'general'
  });
  expect(screen.queryByRole('tab', { name: 'Secrets' })).toBeNull();
});

it('switches to the Global scope with the same grammar and its own routes', () => {
  render(SettingsShell, { scope: 'global', tab: 'usage' });
  expect(screen.getByRole('tablist').getAttribute('aria-label')).toBe('Global settings');
  expect(screen.getAllByRole('tab').map((tab) => [tab.textContent?.trim(), tab.getAttribute('href')])).toEqual([
    ['Preferences', '/settings'],
    ['Providers', '/providers'],
    ['Usage', '/usage'],
    ['Status', '/status'],
    ['Prompts', '/prompts'],
    ['Plugins', '/plugins']
  ]);
  const scope = screen.getByRole('group', { name: 'Settings scope' });
  expect(scope.querySelectorAll('a')).toHaveLength(1);
  expect(scope.querySelector('a')?.textContent?.trim()).toBe('Global host');
  expect(scope.querySelector('a')?.className).toContain('bg-surface-3');
  expect(scope.querySelector('a')?.className).not.toContain('accent-global');
  expect(scope.querySelector('a span[aria-hidden="true"]')?.className).toContain('bg-brand');
  expect(screen.queryByLabelText('Back to Sessions')).toBeNull();
});

it('uses 44px tabs and one neutral underline in both scopes', () => {
  const view = render(SettingsShell, { scope: 'project', project, tab: 'general' });
  expect(screen.getByRole('tab', { name: 'General' }).className).toContain('min-h-11');
  expect(view.container.querySelector('.tab-bar')?.className).toContain('bg-brand');
  expect(view.container.querySelector('.tab-bar')?.className).not.toContain('shadow-[0_0_12px');
});

it('reacts to tab slot additions, hides and replacements', () => {
  const added = registerSlotItem('settings.tabs', {
    id: 'core.settings.reports', pluginId: 'core', order: 46, tabId: 'reports', label: 'Reports', href: '/reports'
  });
  const hidden = hideSlotItem('settings.tabs', 'core', 'core.settings.providers');
  const replaced = replaceSlotItem('settings.tabs', 'core', 'core.settings.status', {
    id: 'core.settings.status', pluginId: 'core', order: 40, tabId: 'status', label: 'Health', href: '/status'
  });
  try {
    render(SettingsShell, { scope: 'global', tab: 'usage' });
    flushSync();
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
      'Preferences', 'Usage', 'Health', 'Prompts', 'Reports', 'Plugins'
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
