import { beforeEach, describe, expect, it, vi } from 'vitest';

const sdk = vi.hoisted(() => {
  const base = vi.fn(() => 'toast-id');
  return Object.assign(base, {
    success: vi.fn(() => 'success-id'),
    error: vi.fn(() => 'error-id'),
    info: vi.fn(() => 'info-id'),
    warning: vi.fn(() => 'warning-id'),
    loading: vi.fn(() => 'loading-id'),
    promise: vi.fn(() => 'promise-id')
  });
});

vi.mock('@ui-sdk/svelte/toast', () => ({ toast: sdk }));

import { toast } from '$lib/toast';

describe('toast wrapper', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('shows success toasts for 2.5 s by default', () => {
    toast.success('Saved');
    expect(sdk.success).toHaveBeenCalledWith('Saved', { duration: 2500 });
  });

  it('lets callers override the success duration and options', () => {
    toast.success('Saved', { description: 'All good', duration: 4000 });
    expect(sdk.success).toHaveBeenCalledWith('Saved', { duration: 4000, description: 'All good' });
  });

  it('keeps error toasts at the sdk 5 s default', () => {
    toast.error('Failed');
    expect(sdk.error).toHaveBeenCalledWith('Failed');
  });

  it('forwards every other toaster call unchanged', () => {
    toast('Plain');
    toast.info('Info');
    toast.warning('Warn');
    toast.loading('Wait');
    toast.promise(Promise.resolve('ok'), { loading: 'a', success: 'b', error: 'c' });
    expect(sdk).toHaveBeenCalledWith('Plain');
    expect(sdk.info).toHaveBeenCalledWith('Info');
    expect(sdk.warning).toHaveBeenCalledWith('Warn');
    expect(sdk.loading).toHaveBeenCalledWith('Wait');
    expect(sdk.promise).toHaveBeenCalled();
  });
});
