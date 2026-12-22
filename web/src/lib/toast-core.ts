import { toast as sdk } from '@ui-sdk/svelte/toast';

type SdkToast = typeof sdk;

export const toast: SdkToast = Object.assign(
  (...args: Parameters<SdkToast>) => sdk(...args),
  sdk,
  {
    success: (message: Parameters<SdkToast['success']>[0], options?: Parameters<SdkToast['success']>[1]) =>
      sdk.success(message, { duration: 2500, ...options })
  }
);
