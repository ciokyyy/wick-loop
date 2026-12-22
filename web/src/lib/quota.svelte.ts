import { api } from '$lib/api';
import type { UsageView } from '$lib/api/types';

type QuotaWindows = UsageView['windows'];

let entries = $state<Record<string, { windows: QuotaWindows }>>({});
const refs = new Map<string, number>();
const timers = new Map<string, ReturnType<typeof setInterval>>();
const inflight = new Map<string, Promise<void>>();
const generations = new Map<string, number>();

export function quotaWindows(provider: string | null | undefined): QuotaWindows {
  return provider ? entries[provider]?.windows ?? [] : [];
}

export function refreshQuota(provider: string): Promise<void> {
  if (!provider) return Promise.resolve();
  const running = inflight.get(provider);
  if (running) return running;
  const generation = generations.get(provider) ?? 0;
  let request: Promise<void>;
  request = api.providerUsage(provider).then(
    (view) => {
      if ((generations.get(provider) ?? 0) !== generation) return;
      entries = { ...entries, [provider]: { windows: view.windows ?? [] } };
    },
    (cause) => {
      console.warn(`Quota refresh for ${provider} failed; keeping known windows`, cause);
    }
  ).finally(() => {
    if (inflight.get(provider) === request) inflight.delete(provider);
  });
  inflight.set(provider, request);
  return request;
}

export function releaseQuota(provider: string): void {
  const count = refs.get(provider) ?? 0;
  if (count > 1) {
    refs.set(provider, count - 1);
    return;
  }
  if (count === 0) return;
  refs.delete(provider);
  const timer = timers.get(provider);
  if (timer !== undefined) clearInterval(timer);
  timers.delete(provider);
  generations.set(provider, (generations.get(provider) ?? 0) + 1);
  inflight.delete(provider);
  const next = { ...entries };
  delete next[provider];
  entries = next;
}

export function acquireQuota(provider: string): () => void {
  if (!provider) return () => {};
  const count = (refs.get(provider) ?? 0) + 1;
  refs.set(provider, count);
  if (count === 1) {
    void refreshQuota(provider);
    timers.set(provider, setInterval(() => void refreshQuota(provider), 60_000));
  }
  let released = false;
  return () => {
    if (released) return;
    released = true;
    releaseQuota(provider);
  };
}
