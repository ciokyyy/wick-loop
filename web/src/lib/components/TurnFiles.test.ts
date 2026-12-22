import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import TurnFiles from './TurnFiles.svelte';
type TurnFile = { path: string; status: string; added: number; removed: number };

const file = (index: number, extra: Partial<TurnFile> = {}): TurnFile => ({
  path: `src/file-${index}.ts`,
  status: 'M',
  added: index,
  removed: index % 2,
  ...extra
});

describe('TurnFiles', () => {
  it('renders collapsed with a summary total of updated files and line changes', () => {
    const files = [
      file(1, { added: 3, removed: 1 }),
      file(2, { added: 2, removed: 0 }),
      file(3, { added: 7, removed: 4 })
    ];
    const { container } = render(TurnFiles, { files });
    const details = container.querySelector('details')!;
    expect(details.hasAttribute('open')).toBe(false);
    const summary = container.querySelector('summary')!;
    expect(summary.textContent).toContain('Updated 3 files');
    expect(summary.textContent).toContain('+12');
    expect(summary.textContent).toContain('−5');
    expect(container.querySelectorAll('[data-testid="turn-file"]')).toHaveLength(3);
  });

  it('uses the singular file label for one file', () => {
    const { container } = render(TurnFiles, { files: [file(1, { added: 4, removed: 2 })] });
    const summary = container.querySelector('summary')!;
    expect(summary.textContent).toContain('Updated 1 file');
    expect(summary.textContent).toContain('+4');
    expect(summary.textContent).toContain('−2');
  });

  it('caps the expanded list at 8 rows and shows all files on click', async () => {
    const files = Array.from({ length: 10 }, (_, index) => file(index + 1));
    const { container } = render(TurnFiles, { files });
    expect(container.querySelectorAll('[data-testid="turn-file"]')).toHaveLength(8);

    await fireEvent.click(screen.getByRole('button', { name: 'Show all' }));

    expect(container.querySelectorAll('[data-testid="turn-file"]')).toHaveLength(10);
    expect(screen.queryByRole('button', { name: 'Show all' })).toBeNull();
  });
});
