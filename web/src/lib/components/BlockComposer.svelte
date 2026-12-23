<script lang="ts">
  import { cancel, sendPrompt } from '$lib/sessionSend.svelte';
  import { activateBoundSession, sessionRuntime } from '$lib/plugins/blockRuntime';

  interface Props {
    projectId: string;
    pluginId: string;
    sessionId?: string | null;
    placeholder?: string;
    label?: string;
    showHeader?: boolean;
    compact?: boolean;
    onselect?: (id: string) => void;
    onNavigate?: (path: string) => void | Promise<void>;
  }

  let {
    sessionId = null,
    placeholder = 'Send a message…',
    label = 'Send'
  }: Props = $props();

  let text = $state('');
  let sending = $state(false);
  let error = $state('');

  $effect(() => {
    activateBoundSession(sessionId);
  });

  const activeId = $derived(sessionId ?? sessionRuntime.selected ?? null);
  const working = $derived(
    (sessionRuntime.selected === activeId && sessionRuntime.feed.status === 'working') ||
      sessionRuntime.inFlightSends > 0 ||
      (activeId ? sessionRuntime.statuses[activeId] === 'working' : false)
  );

  async function submit(event?: SubmitEvent) {
    event?.preventDefault();
    const value = text.trim();
    if (!value || !activeId || sending) return;
    sending = true;
    error = '';
    try {
      activateBoundSession(activeId);
      await sendPrompt(value, []);
      text = '';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      sending = false;
    }
  }

  async function stop() {
    error = '';
    try {
      await cancel();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<form class="wick-block-composer" part="composer" onsubmit={submit}>
  <textarea
    class="wick-block-composer-input"
    rows="1"
    aria-label={placeholder}
    {placeholder}
    bind:value={text}
    disabled={!activeId || sending}
    onkeydown={onKeydown}
  ></textarea>
  {#if working}
    <button type="button" class="wick-block-composer-send" data-action="cancel" onclick={stop}>Stop</button>
  {:else}
    <button type="submit" class="wick-block-composer-send" disabled={!activeId || sending || !text.trim()}>
      {sending ? 'Sending…' : label}
    </button>
  {/if}
  {#if error}<div class="wick-block-composer-error" role="alert">{error}</div>{/if}
</form>
