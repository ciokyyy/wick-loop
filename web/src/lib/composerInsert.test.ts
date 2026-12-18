import { beforeEach, describe, expect, it } from 'vitest';
import { insertIntoComposer, takeComposerInsert } from './composerInsert.svelte';

beforeEach(() => {
  takeComposerInsert('s1');
  takeComposerInsert('s2');
});

describe('composer insert channel', () => {
  it('returns pending text once and clears it', () => {
    insertIntoComposer('s1', 'Fix the issue');
    expect(takeComposerInsert('s1')).toBe('Fix the issue');
    expect(takeComposerInsert('s1')).toBeNull();
  });

  it('replaces pending text on a later insert', () => {
    insertIntoComposer('s1', 'first');
    insertIntoComposer('s1', 'second');
    expect(takeComposerInsert('s1')).toBe('second');
  });

  it('keeps sessions apart', () => {
    insertIntoComposer('s1', 'for s1');
    expect(takeComposerInsert('s2')).toBeNull();
    expect(takeComposerInsert('s1')).toBe('for s1');
  });
});
