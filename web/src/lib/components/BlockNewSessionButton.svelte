<script lang="ts">
  import { api } from '$lib/api';
  import { appSessionPath } from '$lib/apps/paths';
  import { addAppSession, sessionRuntime } from '$lib/plugins/blockRuntime';

  interface Props {
    projectId: string;
    pluginId: string;
    label?: string;
    sessionId?: string | null;
    onselect?: (id: string) => void;
    onNavigate?: (path: string) => void | Promise<void>;
  }

  let { projectId, pluginId, label = 'New Session', onselect, onNavigate }: Props = $props();
  let creating = $state(false);
  let error = $state('');

  async function create() {
    if (creating || !projectId) return;
    creating = true;
    error = '';
    try {
      const created = await api.createSession(projectId, undefined, sessionRuntime.settings.default_model);
      addAppSession(projectId, created);
      if (onselect) onselect(created.id);
      else await onNavigate?.(appSessionPath(pluginId, created.id));
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      creating = false;
    }
  }
</script>

<span class="wick-block-new-wrap">
  <button type="button" class="wick-block-new" part="new-session-button" disabled={creating} onclick={create}>
    {creating ? 'Creating…' : label}
  </button>
  {#if error}<span class="wick-block-error" role="alert">{error}</span>{/if}
</span>
