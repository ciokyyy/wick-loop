import { render } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import Tooltip from './tooltip.svelte';

describe('Tooltip', () => {
  it('renders its child icon/content inside the trigger button', () => {
    const children = createRawSnippet(() => ({
      render: () => '<svg data-testid="tooltip-child" class="size-4"></svg>'
    }));
    const { getByTestId } = render(Tooltip, { label: 'Settings', shortcut: '⌘,', children });
    const icon = getByTestId('tooltip-child');
    const trigger = icon.closest('button');
    expect(trigger).toBeTruthy();
    expect(trigger?.getAttribute('aria-label')).toBe('Settings');
  });
});
