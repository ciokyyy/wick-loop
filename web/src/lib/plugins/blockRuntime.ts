import { untrack } from 'svelte';
import { sessionRuntime } from '$lib/sessionRuntime.svelte';

export { sessionRuntime };
export { appsStore, addAppSession, loadAppSessions } from '$lib/apps/store.svelte';

export function activateBoundSession(id: string | null | undefined) {
  if (!id) return;
  untrack(() => {
    if (sessionRuntime.selected !== id) sessionRuntime.syncSelectedStream(id);
  });
}
