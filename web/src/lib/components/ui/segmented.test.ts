import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import Segmented from './segmented.svelte';

describe('Segmented', () => {
  it('renders one radio group and reports value changes', async () => {
    const onValueChange = vi.fn();
    render(Segmented, {
      label: 'Mode',
      value: 'one',
      items: [
        { value: 'one', label: 'One' },
        { value: 'two', label: 'Two' }
      ],
      onValueChange
    });
    expect(screen.getByRole('radiogroup', { name: 'Mode' })).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'One' }).className).toContain('max-sm:min-h-11');
    expect(screen.getByRole('radio', { name: 'One' }).getAttribute('aria-checked')).toBe('true');
    await fireEvent.click(screen.getByRole('radio', { name: 'Two' }));
    expect(onValueChange).toHaveBeenCalledWith('two');
  });

  it('renders dot links with one accent and aria-current', () => {
    render(Segmented, {
      label: 'Scope',
      value: 'project',
      items: [
        { value: 'project', label: 'Local', href: '/p', dot: true },
        { value: 'global', label: 'Global', href: '/settings', dot: true }
      ]
    });
    const local = screen.getByRole('link', { name: 'Local' });
    expect(local.getAttribute('aria-current')).toBe('page');
    expect(local.querySelector('span[aria-hidden="true"]')?.className).toContain('bg-brand');
    const global = screen.getByRole('link', { name: 'Global' });
    expect(global.getAttribute('aria-current')).toBeNull();
    expect(global.querySelector('span[aria-hidden="true"]')?.className).toContain('bg-fg-4');
  });

  it('notifies when the selected value itself is clicked', async () => {
    const onValueChange = vi.fn();
    render(Segmented, {
      label: 'Mode',
      value: 'one',
      items: [
        { value: 'one', label: 'One' },
        { value: 'two', label: 'Two' }
      ],
      onValueChange
    });
    await fireEvent.click(screen.getByRole('radio', { name: 'One' }));
    expect(onValueChange).toHaveBeenCalledWith('one');
  });

  it('exposes a disabled group and ignores clicks', async () => {
    const onValueChange = vi.fn();
    render(Segmented, {
      label: 'Disabled mode',
      value: 'one',
      disabled: true,
      items: [
        { value: 'one', label: 'One' },
        { value: 'two', label: 'Two' }
      ],
      onValueChange
    });
    const group = screen.getByRole('radiogroup', { name: 'Disabled mode' });
    expect(group.getAttribute('aria-disabled')).toBe('true');
    const two = screen.getByRole('radio', { name: 'Two' });
    expect(two.getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(two);
    expect(onValueChange).not.toHaveBeenCalled();
  });
});
