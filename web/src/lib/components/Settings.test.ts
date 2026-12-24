import { fireEvent, render, within } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { Model, PluginStatusDto, Settings as SettingsData } from '$lib/api/types';
import { pushSubscribed } from '$lib/notify';
import { pluginStore } from '$lib/plugins/store.svelte';
import Settings from './Settings.svelte';

vi.mock('$lib/api', () => ({ api: { listToolKeys: vi.fn(async () => []), listPrompts: vi.fn(async () => []) } }));
vi.mock('$lib/notify', () => ({
  disablePush: vi.fn(async () => {}),
  pushSubscribed: vi.fn(async () => false),
  sendTestPush: vi.fn(async () => 'ok')
}));

const saved: SettingsData = {
  title_generation: true, title_model: 'model', default_model: 'model',
  spec_reviewer: [{ model: 'model', reasoning_effort: null }],
  standards_reviewer: [{ model: 'model', reasoning_effort: null }],
  design_reviewer: [{ model: 'model', reasoning_effort: null }],
  subagent_tiers: {
    smol: [{ model: 'model', reasoning_effort: null }],
    mid: [{ model: 'model', reasoning_effort: null }],
    top: [{ model: 'model', reasoning_effort: null }]
  },
  goldfish_tiers: {
    smol: [],
    mid: [],
    top: [{ model: 'model', reasoning_effort: 'high' }]
  },
  proxy_compression: true, ponytail_default_level: 'full',
  max_context_limit: 75, min_pressure_benefit_tokens: 0, emergency_threshold_percent: 95,
  preserve_recent_messages: 4, protected_tools: [], inject_tool: true, inject_nudge: true,
  tier2_trigger: 1000, tier3_trigger: 2000, base_url: '', allowed_roots: []
};
const models: Model[] = [
  { id: 'model', provider: 'pi', label: 'Model', kind: 'chat', efforts: ['low', 'high'],
    image_input: false, context_window: 100000, source: 'pi', stale: false, updated_at: 0 },
  { id: 'fast', provider: 'agy', label: 'Fast', kind: 'chat', efforts: ['low'],
    image_input: false, context_window: 100000, source: 'agy', stale: false, updated_at: 0 }
];

const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.prompts', true), pluginEntry('plugin.push', true)];
  vi.mocked(pushSubscribed).mockClear();
  vi.mocked(pushSubscribed).mockResolvedValue(false);
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.restoreAllMocks();
});
it('saves independent reviewer reasoning defaults without mutating saved settings', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });
  const spec = within(view.getByRole('radiogroup', { name: 'Spec reviewer rung 1 reasoning effort', hidden: true }));
  const standards = within(view.getByRole('radiogroup', { name: 'Standards reviewer rung 1 reasoning effort', hidden: true }));
  await fireEvent.click(spec.getByRole('radio', { name: 'low', hidden: true }));
  await fireEvent.click(standards.getByRole('radio', { name: 'high', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Save changes' }));
  expect(onsave).toHaveBeenCalledWith(expect.objectContaining({
    spec_reviewer: [{ model: 'model', reasoning_effort: 'low' }],
    standards_reviewer: [{ model: 'model', reasoning_effort: 'high' }]
  }));
  expect(saved.spec_reviewer[0].reasoning_effort).toBeNull();
});

it('saves intelligence tier presets and resets effort on model change without mutating saved settings', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });
  const smol = within(view.getByRole('radiogroup', { name: 'Smol tier rung 1 reasoning effort', hidden: true }));
  const top = within(view.getByRole('radiogroup', { name: 'Top tier rung 1 reasoning effort', hidden: true }));
  await fireEvent.click(smol.getByRole('radio', { name: 'low', hidden: true }));
  await fireEvent.click(top.getByRole('radio', { name: 'high', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Show smol tier rung 1 model options', hidden: true }));
  await fireEvent.click(view.getByRole('option', { name: /Fast/, hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Save changes' }));
  expect(onsave).toHaveBeenCalledWith(expect.objectContaining({
    subagent_tiers: {
      smol: [{ model: 'fast', reasoning_effort: null }],
      mid: [{ model: 'model', reasoning_effort: null }],
      top: [{ model: 'model', reasoning_effort: 'high' }]
    }
  }));
  expect(saved.subagent_tiers.smol).toEqual([{ model: 'model', reasoning_effort: null }]);
});

it('edits goldfish tier ladders separately and leaves empty ladders empty', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });
  const top = within(view.getByRole('radiogroup', { name: 'Goldfish top tier rung 1 reasoning effort', hidden: true }));
  await fireEvent.click(top.getByRole('radio', { name: 'low', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Add Goldfish smol tier fallback', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Save changes' }));
  expect(onsave).toHaveBeenCalledWith(expect.objectContaining({
    goldfish_tiers: {
      smol: [{ model: 'model', reasoning_effort: null }],
      mid: [],
      top: [{ model: 'model', reasoning_effort: 'low' }]
    },
    subagent_tiers: {
      smol: [{ model: 'model', reasoning_effort: null }],
      mid: [{ model: 'model', reasoning_effort: null }],
      top: [{ model: 'model', reasoning_effort: null }]
    }
  }));
  expect(saved.goldfish_tiers.top).toEqual([{ model: 'model', reasoning_effort: 'high' }]);
});

it('adds, reorders, and removes fallback ladder rungs without mutating saved settings', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });
  const singleRemove = view.getByRole('button', { name: 'Remove Spec reviewer rung 1', hidden: true }) as HTMLButtonElement;
  expect(singleRemove.disabled).toBe(true);

  await fireEvent.click(view.getByRole('button', { name: 'Add Spec reviewer fallback', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Show spec reviewer rung 2 model options', hidden: true }));
  await fireEvent.click(view.getByRole('option', { name: /Fast/, hidden: true }));
  const rung2Effort = within(view.getByRole('radiogroup', { name: 'Spec reviewer rung 2 reasoning effort', hidden: true }));
  await fireEvent.click(rung2Effort.getByRole('radio', { name: 'low', hidden: true }));

  await fireEvent.click(view.getByRole('button', { name: 'Move Spec reviewer rung 2 up', hidden: true }));

  await fireEvent.click(view.getByRole('button', { name: 'Add Mid tier fallback', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Add Mid tier fallback', hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Show mid tier rung 3 model options', hidden: true }));
  await fireEvent.click(view.getByRole('option', { name: /Fast/, hidden: true }));
  await fireEvent.click(view.getByRole('button', { name: 'Remove Mid tier rung 2', hidden: true }));

  await fireEvent.click(view.getByRole('button', { name: 'Save changes' }));
  expect(onsave).toHaveBeenCalledWith(expect.objectContaining({
    spec_reviewer: [
      { model: 'fast', reasoning_effort: 'low' },
      { model: 'model', reasoning_effort: null }
    ],
    subagent_tiers: expect.objectContaining({
      mid: [
        { model: 'model', reasoning_effort: null },
        { model: 'fast', reasoning_effort: null }
      ]
    })
  }));
  expect(saved.spec_reviewer).toEqual([{ model: 'model', reasoning_effort: null }]);
  expect(saved.subagent_tiers.mid).toEqual([{ model: 'model', reasoning_effort: null }]);
});

it('saves the base URL used for share links and carries the hidden flags through', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });

  await fireEvent.change(view.getByPlaceholderText('https://box.ts.net'), {
    target: { value: 'https://box.ts.net' }
  });
  await fireEvent.click(view.getByRole('button', { name: 'Save changes' }));

  expect(onsave).toHaveBeenCalledWith(
    expect.objectContaining({ base_url: 'https://box.ts.net', inject_tool: true })
  );
});

it('keeps Save actions inline and shows the dirty count without a jump row', async () => {
  const onsave = vi.fn();
  const view = render(Settings, { settings: saved, models, onsave });
  expect(view.queryByRole('group', { name: 'Jump to a settings section' })).toBeNull();
  expect(document.getElementById('g-context')).toBeTruthy();
  expect(view.queryByText('All changes saved')).toBeNull();
  const save = view.getByRole('button', { name: 'Save changes' }) as HTMLButtonElement;
  const revert = view.getByRole('button', { name: 'Revert' }) as HTMLButtonElement;
  expect(save.disabled).toBe(true);
  expect(revert.disabled).toBe(true);
  const presets = within(view.getByRole('radiogroup', { name: 'Pressure band presets' }));
  await fireEvent.click(presets.getByRole('radio', { name: '80%' }));
  expect(view.getByText('1 unsaved change')).toBeTruthy();
  expect(save.disabled).toBe(false);
  expect(revert.disabled).toBe(false);
  expect(presets.getByRole('radio', { name: '80%' }).getAttribute('aria-checked')).toBe('true');
  await fireEvent.click(revert);
  expect(save.disabled).toBe(true);
  expect(onsave).not.toHaveBeenCalled();
});

it('hides Prompts and skips listPrompts when plugin.prompts is disabled', () => {
  pluginStore.plugins = [pluginEntry('plugin.prompts', false)];
  const listPrompts = vi.spyOn(api, 'listPrompts');
  const view = render(Settings, { settings: saved, models, onsave: vi.fn() });
  expect(view.queryByRole('button', { name: 'Prompts' })).toBeNull();
  expect(document.getElementById('g-prompts')).toBeNull();
  expect(listPrompts).not.toHaveBeenCalled();
});

it('hides Notifications and skips pushSubscribed when plugin.push is disabled', () => {
  pluginStore.plugins = [pluginEntry('plugin.prompts', true), pluginEntry('plugin.push', false)];
  vi.mocked(pushSubscribed).mockClear();
  const view = render(Settings, { settings: saved, models, onsave: vi.fn() });
  expect(view.queryByRole('heading', { name: 'Notifications' })).toBeNull();
  expect(view.queryByRole('button', { name: 'Send test' })).toBeNull();
  expect(view.queryByRole('button', { name: 'Turn on' })).toBeNull();
  expect(document.getElementById('g-notifications')).toBeNull();
  expect(view.queryByRole('button', { name: 'Alerts' })).toBeNull();
  expect(pushSubscribed).not.toHaveBeenCalled();
});

it('renders tool key rows without a nested scroll region', async () => {
  vi.mocked(api.listToolKeys).mockResolvedValueOnce([{ name: 'brave', set: true, variable: 'BRAVE_API_KEY' }]);
  const view = render(Settings, { settings: saved, models, onsave: vi.fn() });
  const variable = await view.findByText('BRAVE_API_KEY');
  expect(variable).toBeTruthy();
  expect(variable.closest('[class*="max-h-"]')).toBeNull();
  expect(view.container.querySelector('[aria-label="Search API keys"]')).toBeNull();
});
