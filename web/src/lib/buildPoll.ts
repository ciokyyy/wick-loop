import type { BuildSummary } from './api/types';

export function pollVisible<T>(
  load: () => Promise<T>,
  apply: (value: T) => void,
  ms: number,
  onError?: (error: unknown) => void
): () => void {
  const refresh = () => {
    if (document.visibilityState !== 'visible') return;
    load()
      .then(apply)
      .catch((error) => {
        onError?.(error);
      });
  };
  refresh();
  const timer = setInterval(refresh, ms);
  document.addEventListener('visibilitychange', refresh);
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', refresh);
  };
}

export function pollBuilds(
  load: () => Promise<BuildSummary[]>,
  apply: (builds: Map<string, BuildSummary>) => void
): () => void {
  return pollVisible(
    load,
    (list) => apply(new Map(list.map((build) => [build.sessionId, build]))),
    5000
  );
}
