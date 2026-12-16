import { fireEvent, render } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import ModelPicker from '$lib/components/ModelPicker.svelte';
import NewSessionDialog from '$lib/components/NewSessionDialog.svelte';
import type { Model } from '$lib/api/types';

const models: Model[] = [
  {
    id: 'gemini-3.8-flash',
    provider: 'agy',
    label: 'Gemini 3.8 Flash',
    kind: 'chat',
    efforts: [],
    image_input: true,
    context_window: 1_048_576,
    source: 'agy',
    stale: false,
    updated_at: 0
  },
  {
    id: 'gemini-2.5-pro',
    provider: 'agy',
    label: 'Gemini 2.5 Pro',
    kind: 'chat',
    efforts: ['high'],
    image_input: true,
    context_window: 1_048_576,
    source: 'agy',
    stale: true,
    updated_at: 0
  }
];

describe('ModelPicker', () => {
  it('lists models with their context window and reports a selection', async () => {
    const onchange = vi.fn();
    const { getByRole } = render(ModelPicker, {
      models,
      value: 'gemini-3.8-flash',
      onchange
    });

    const trigger = getByRole('button', { name: 'Show model options' });
    expect(trigger.textContent).toContain('Gemini 3.8 Flash');
    await fireEvent.click(trigger);
    expect(getByRole('option', { name: /Gemini 3.8 Flash · 1M/ })).toBeTruthy();
    expect(getByRole('option', { name: /Gemini 2.5 Pro · 1M · stale/ })).toBeTruthy();

    await fireEvent.click(getByRole('option', { name: /Gemini 2.5 Pro/ }));
    expect(onchange).toHaveBeenCalledWith('gemini-2.5-pro');
  });
});

describe('NewSessionDialog model picker', () => {
  it('carries the selected model into the create request', async () => {
    const oncreate = vi.fn();
    const { findByRole, getByRole } = render(NewSessionDialog, {
      open: true,
      projects: [{ id: 'proj_1', name: 'Demo', root: '/tmp/demo', tools: [] }],
      models,
      oncreate
    });

    const trigger = await findByRole('button', { name: 'Show model options' });
    expect(trigger.textContent).toContain('Gemini 3.8 Flash');
    await fireEvent.click(trigger);
    const option = await findByRole('option', { name: /Gemini 2.5 Pro/ });
    await fireEvent.click(option);
    await fireEvent.click(getByRole('button', { name: 'Create' }));

    expect(oncreate).toHaveBeenCalledWith(
      expect.objectContaining({ projectId: 'proj_1', model: 'gemini-2.5-pro' })
    );
  });
});

it('filters models by label/provider without dropping the current selection', async () => {
  const view = render(ModelPicker, { models, value: 'gemini-3.8-flash', searchable: true });
  await fireEvent.click(view.getByRole('button', { name: 'Show model options' }));
  await fireEvent.input(view.getByRole('combobox', { name: 'Model' }), { target: { value: 'missing' } });
  expect(view.queryByRole('option', { name: /Gemini 2.5 Pro/ })).toBeNull();
  expect(view.getByRole('combobox')).toHaveProperty('value', 'missing');
  expect(view.getByRole('button', { name: 'Show model options' }).textContent).toContain('Gemini 3.8 Flash');
  await fireEvent.input(view.getByRole('combobox', { name: 'Model' }), { target: { value: 'agy' } });
  expect(view.getByRole('option', { name: /Gemini 2.5 Pro/ })).toBeTruthy();
});

it('searches model names and groups matches by harness and provider', async () => {
  const { getByRole, queryByRole, getByText } = render(ModelPicker, { models, searchable: true });
  await fireEvent.click(getByRole('button', { name: 'Show model options' }));
  const input = getByRole('combobox', { name: 'Model' });
  await fireEvent.input(input, { target: { value: 'flash' } });
  expect(getByRole('option', { name: /Gemini 3.8 Flash/ })).toBeTruthy();
  expect(queryByRole('option', { name: /Gemini 2.5 Pro/ })).toBeNull();
  expect(getByText('Antigravity · agy')).toBeTruthy();
});

it('keeps the selected model when its option is selected again', async () => {
  const onchange = vi.fn();
  const view = render(ModelPicker, { models, value: 'gemini-3.8-flash', onchange });
  await fireEvent.click(view.getByRole('button', { name: 'Show model options' }));
  await fireEvent.click(view.getByRole('option', { name: /Gemini 3.8 Flash/ }));
  expect(view.getByRole('button', { name: 'Show model options' }).textContent).toContain('Gemini 3.8 Flash');
  expect(onchange).not.toHaveBeenCalledWith('');
});

it('keeps long model lists compact, searchable, and gives each option a provider logo', async () => {
  const many: Model[] = Array.from({ length: 120 }, (_, i) => ({ ...models[0], id: `m-${i}`, label: `Model ${i}` }));
  const view = render(ModelPicker, { models: many, value: 'm-0' });
  await fireEvent.click(view.getByRole('button', { name: 'Show model options' }));
  expect(view.getByTestId('model-viewport').className).toContain('max-h-');
  await fireEvent.input(view.getByRole('combobox', { name: 'Model' }), { target: { value: 'Model 119' } });
  const rendered = view.getAllByRole('option');
  expect(rendered.length).toBe(1);
  expect(rendered[0].querySelector('svg')).toBeTruthy();
});

it('exposes a reasoning effort footer when efforts are supplied', async () => {
  const oneffort = vi.fn();
  const view = render(ModelPicker, {
    models,
    value: 'gemini-2.5-pro',
    efforts: ['low', 'max'],
    effort: 'low',
    oneffort
  });
  await fireEvent.click(view.getByRole('button', { name: 'Show model options' }));
  await fireEvent.click(view.getByRole('button', { name: 'max' }));
  expect(oneffort).toHaveBeenCalledWith('max');
});
