<script lang="ts">
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import {
    PasswordInput,
    PasswordInputControl,
    PasswordInputToggle
  } from '@ui-sdk/svelte/password-input';
  import { toast } from '$lib/toast';
  import Brand from './Brand.svelte';
  import Plug from '@lucide/svelte/icons/plug';
  import Search from '@lucide/svelte/icons/search';
  import EmptyState from './EmptyState.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { api } from '$lib/api';
  import { fade } from 'svelte/transition';
  import { flip, flipAnimation, flipReady, motionParams, slideDown } from '$lib/motion';
  import type { LoginView, Model, ProviderView } from '$lib/api/types';

  let { onmodels = () => {} }: { onmodels?: (models: Model[]) => void } = $props();
  let models = $state<Model[]>([]);

  let providers = $state<ProviderView[]>([]);
  let login = $state<LoginView | null>(null);
  let codex = $state<LoginView | null>(null);
  let claude = $state<LoginView | null>(null);
  let code = $state('');
  let label = $state('');
  let address = $state('');
  let search = $state('');
  let picked = $state<string | null>(null);
  let pickedKey = $state('');
  let error = $state('');
  let loading = $state(false);
  let refreshing = $state(false);
  let copied = $state(false);
  let poll: ReturnType<typeof setInterval> | null = null;
  let codexPoll: ReturnType<typeof setInterval> | null = null;
  let claudePoll: ReturnType<typeof setInterval> | null = null;

  async function refresh() {
    try {
      providers = await api.listProviders();
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    }
  }

  function watch(id: string) {
    stopWatch();
    poll = setInterval(() => {
      void (async () => {
        try {
          login = await api.getAgyLogin(id);
          if (login.state !== 'running') {
            stopWatch();
            void refresh();
          }
        } catch (cause) {
          error = String(cause);
          stopWatch();
          login = null;
        }
      })();
    }, 1000);
  }

  function stopWatch() {
    if (poll) clearInterval(poll);
    poll = null;
  }

  function watchCodex(id: string) {
    stopCodexWatch();
    codexPoll = setInterval(() => {
      void (async () => {
        try {
          codex = await api.getCodexLogin(id);
          if (codex.state !== 'running') {
            stopCodexWatch();
            await refresh();
            if (codex.state === 'succeeded') setModels(await api.refreshModels());
          }
        } catch (cause) {
          error = String(cause);
          stopCodexWatch();
          codex = null;
        }
      })();
    }, 1000);
  }

  function stopCodexWatch() {
    if (codexPoll) clearInterval(codexPoll);
    codexPoll = null;
  }

  function watchClaude(id: string) {
    stopClaudeWatch();
    claudePoll = setInterval(() => {
      void (async () => {
        try {
          claude = await api.getClaudeLogin(id);
          if (claude.state !== 'running') {
            stopClaudeWatch();
            await refresh();
            if (claude.state === 'succeeded') setModels(await api.refreshModels());
          }
        } catch (cause) {
          error = String(cause);
          stopClaudeWatch();
          claude = null;
        }
      })();
    }, 1000);
  }

  function stopClaudeWatch() {
    if (claudePoll) clearInterval(claudePoll);
    claudePoll = null;
  }

  async function startClaude() {
    loading = true;
    error = '';
    try {
      claude = await api.startClaudeLogin();
      code = '';
      watchClaude(claude.id);
      toast.success('Sign-in started');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function completeClaude() {
    if (!claude) return;
    loading = true;
    error = '';
    try {
      claude = await api.completeClaudeLogin(claude.id, code);
      code = '';
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function cancelClaude() {
    if (!claude) return;
    stopClaudeWatch();
    try {
      await api.cancelClaudeLogin(claude.id);
      claude = null;
      await refresh();
    } catch (cause) {
      error = String(cause);
    }
  }

  async function startCodex() {
    loading = true;
    error = '';
    try {
      codex = await api.startCodexLogin();
      watchCodex(codex.id);
      toast.success('Sign-in started');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function cancelCodex() {
    if (!codex) return;
    stopCodexWatch();
    try {
      await api.cancelCodexLogin(codex.id);
      codex = null;
      await refresh();
    } catch (cause) {
      error = String(cause);
    }
  }

  async function signIn() {
    loading = true;
    error = '';
    try {
      login = await api.startAgyLogin(label);
      address = '';
      watch(login.id);
      toast.success('Sign-in started');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function complete() {
    if (!login) return;
    loading = true;
    error = '';
    try {
      login = await api.completeAgyLogin(login.id, address);
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function cancel() {
    if (!login) return;
    stopWatch();
    try {
      await api.cancelAgyLogin(login.id);
      login = null;
      await refresh();
    } catch (cause) {
      error = String(cause);
    }
  }

  async function signOut(id: string) {
    if (!window.confirm('Remove this Account? Its saved credentials are deleted.')) return;
    try {
      await api.signOutAccount(id);
      await refresh();
      toast.success('Account removed');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    }
  }

  const connected = $derived(providers.filter((p) => p.signedIn || p.auth === 'login'));
  const addable = $derived(
    providers.filter(
      (p) => p.auth === 'key' && !p.signedIn && p.name.toLowerCase().includes(search.trim().toLowerCase())
    )
  );

  const flowOf = (id: string) => (id === 'agy' ? login : id === 'openai-codex' ? codex : id === 'claude' ? claude : null);
  function setModels(list: Model[]) {
    models = list;
    onmodels(list);
  }
  function priceLabel(model: Model): string {
    const cost = model.cost;
    if (!cost) return '';
    const fmt = (value: number) => `$${value.toFixed(2)}`;
    return `${fmt(cost.inputPerM)} in / ${fmt(cost.outputPerM)} out per 1M`;
  }
  const cliStatus = (text = '') =>
    text
      .split(/[\r\n]+/)
      .map((line) => line.trim())
      .filter((line) => line.length > 8)
      .pop() ?? '';
  function start(id: string) {
    if (id === 'agy') return signIn();
    if (id === 'claude') return startClaude();
    if (id === 'openai-codex') return startCodex();
  }
  function cancelFlow(id: string) {
    if (id === 'agy') return cancel();
    if (id === 'claude') return cancelClaude();
    return cancelCodex();
  }
  function dismiss(id: string) {
    if (id === 'agy') login = null;
    else if (id === 'claude') claude = null;
    else codex = null;
  }

  async function saveKey(id: string) {
    loading = true;
    error = '';
    try {
      await api.setProviderKey(id, pickedKey);
      pickedKey = '';
      picked = null;
      await refresh();
      setModels(await api.refreshModels());
      toast.success('API key saved');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      loading = false;
    }
  }

  async function refreshModels() {
    refreshing = true;
    error = '';
    try {
      setModels(await api.refreshModels());
      toast.success('Models refreshed');
    } catch (cause) {
      error = String(cause);
      toast.error(error);
    } finally {
      refreshing = false;
    }
  }

  async function copy() {
    if (!login?.url) return;
    try {
      await navigator.clipboard.writeText(login.url);
      copied = true;
      toast.success('Link copied');
      setTimeout(() => (copied = false), 1500);
    } catch (cause) {
      toast.error(String(cause));
    }
  }

  onMount(() => {
    void refresh();
    void (async () => {
      try {
        if (typeof api.listModels === 'function') models = await api.listModels();
      } catch {
      }
    })();
    return () => {
      stopWatch();
      stopCodexWatch();
      stopClaudeWatch();
    };
  });
  onDestroy(() => {
    stopWatch();
    stopCodexWatch();
    stopClaudeWatch();
  });
</script>

<section class="flex flex-col gap-6 p-4 [--brand:var(--accent-global)] [--brand-strong:var(--accent-global-strong)] [--ring:var(--accent-global)] sm:gap-7 sm:p-6">
    <div class="flex min-h-11 items-center justify-between gap-3 rounded-2xl border border-border/80 bg-surface-1/85 px-4 py-2.5 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:px-6">
      <span class="text-[13px] text-fg-4 tabular-nums">
        {connected.length} connected · {addable.length} available
      </span>
      <div class="flex shrink-0 gap-2">
        <button class="btn btn-outline ui-press max-sm:min-h-11" disabled={loading || refreshing} onclick={() => void refreshModels()}>
          {refreshing ? 'Refreshing…' : 'Refresh models'}
        </button>
      </div>
    </div>

    {#if error}
      <p class="rounded-2xl border border-status-failed/40 bg-status-failed/10 px-4 py-3 text-[13px] text-failed-fg shadow-card" role="alert" transition:slideDown>
        {error}
      </p>
    {/if}

    {#if models.length > 0}
      <div class="grid gap-3">
        <h2 class="text-[14px] font-semibold text-fg-1">Models</h2>
        <ScrollList
          label="Models"
          maxHeight="max-h-[280px]"
          class="rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]"
        >
          <div class="grid gap-2 p-4 sm:grid-cols-2 sm:p-6">
            {#each models as model (model.id)}
              <div class="flex min-h-11 min-w-0 items-center justify-between gap-2 rounded-xl border border-border/70 bg-surface-0/70 px-3 py-2.5">
                <div class="min-w-0">
                  <div class="truncate font-mono text-[13px] text-fg-1">{model.id}</div>
                  <div class="truncate text-[12px] text-fg-4">{model.provider} · {model.label}</div>
                </div>
                {#if model.cost}
                  <span class="chip shrink-0 border-[var(--accent-global)]/30 bg-[var(--accent-global-soft)] font-mono text-[11px] text-accent-global-fg" title="USD per 1M tokens">
                    {priceLabel(model)}
                  </span>
                {/if}
              </div>
            {/each}
          </div>
        </ScrollList>
      </div>
    {/if}

    <div class="grid gap-3">
      <h2 class="text-[14px] font-semibold text-fg-1">Connected</h2>
      <div class="rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
        {#if connected.length > 0}
          <ScrollList label="Connected providers" maxHeight="max-h-[320px]">
            <div class="divide-y divide-border/70">
              {#each connected as provider (provider.id)}
                {@const flow = flowOf(provider.id)}
                <div class="px-4 py-3 sm:px-6">
                  <div class="flex min-h-11 flex-wrap items-center justify-between gap-3">
                    <div class="flex min-w-[9rem] items-center gap-2.5">
                      <Brand id={provider.id} size={20} />
                      <div class="min-w-0">
                        <div class="flex items-center gap-2">
                          <div class="truncate text-[13px] font-semibold text-fg-1">{provider.name}</div>
                          <span class="rounded-full border border-status-done/30 bg-status-done/10 px-1.5 py-0.5 text-[11px] font-medium text-status-done">
                            {provider.auth === 'key' ? 'Key' : 'Account'}
                          </span>
                        </div>
                        <div class="flex items-center gap-1.5 truncate text-[13px] text-fg-4">
                          <span class="inline-block size-1.5 shrink-0 rounded-full {provider.signedIn ? 'bg-status-done' : 'bg-fg-4'}"></span>
                          <span class="truncate">
                            {provider.auth === 'key'
                              ? `API key · ${provider.signedIn ? 'Configured' : 'Not configured'}`
                              : `Browser sign-in · ${provider.signedIn ? 'Signed in' : 'Signed out'}`}
                          </span>
                        </div>
                      </div>
                    </div>
                    {#if provider.auth === 'login' && flow?.state !== 'running'}
                      <div class="ml-auto flex shrink-0 items-center gap-2">
                        {#if provider.id === 'agy'}
                          <Input
                            class="field w-36 text-[13px]"
                            placeholder="Label (optional)"
                            aria-label="Account label"
                            bind:value={label}
                          />
                        {/if}
                        <button class="btn btn-outline ui-press max-sm:min-h-11" disabled={loading} onclick={() => void start(provider.id)}>
                          {provider.signedIn ? (provider.id === 'agy' ? 'Add account' : 'Reconnect') : 'Connect'}
                        </button>
                      </div>
                    {/if}
                  </div>

                  {@render providerFlow(provider, flow)}

                  {#if provider.accounts.length}
                    <ul class="mt-2 divide-y divide-border/70 rounded-xl border border-border/70 bg-surface-0/60">
                      {#each provider.accounts as account (account.id)}
                        <li
                          class="flex items-center justify-between gap-3 px-3.5 py-2.5"
                          use:flipReady
                          animate:flip={flipAnimation()}
                          out:fade={motionParams()}
                        >
                          <div class="min-w-0">
                            <div class="truncate text-[13px]">{account.label}</div>
                            {#if provider.auth !== 'key'}
                              <div class="text-[12px] text-fg-4">
                                {account.signedIn ? `Tier ${account.tier || 'unknown'}` : 'Not signed in'}
                              </div>
                            {/if}
                          </div>
                          {#if account.signedIn}
                            <button class="btn btn-ghost ui-press shrink-0" onclick={() => void signOut(account.id)}>
                              {provider.auth === 'key' ? 'Remove key' : 'Sign out'}
                            </button>
                          {/if}
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </div>
              {/each}
            </div>
          </ScrollList>
        {/if}
        {#if connected.length === 0}
<div class="px-4 py-4 sm:px-6">
            <EmptyState icon={Plug} title="No provider connected." description="Connect a provider below to use its models." />
          </div>
        {/if}
      </div>
    </div>

    <div class="grid gap-3">
      <h2 class="text-[14px] font-semibold text-fg-1">Available</h2>
      <div class="rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
        {#if addable.length > 0}
          <div class="border-b border-border/60 px-4 py-3 sm:px-6">
            <Input
              class="field w-full"
              placeholder="Search providers"
              aria-label="Search providers"
              bind:value={search}
            />
          </div>
        {/if}
        <ScrollList label="Available providers" maxHeight="max-h-[340px]">
          <ul class="divide-y divide-border/70">
            {#each addable as provider (provider.id)}
              <li class="px-4 py-3 sm:px-6">
                <div class="flex min-h-10 items-center justify-between gap-3">
                  <div class="flex min-w-0 items-center gap-2.5">
                    <Brand id={provider.id} size={20} />
                    <div class="min-w-0">
                      <div class="truncate text-[13px] font-semibold text-fg-1">{provider.name}</div>
                      <div class="text-[13px] text-fg-4">API key</div>
                    </div>
                  </div>
                  <button
                    class="btn btn-outline ui-press shrink-0 max-sm:min-h-11"
                    onclick={() => ((picked = picked === provider.id ? null : provider.id), (pickedKey = ''))}
                  >
                    {picked === provider.id ? 'Cancel' : 'Connect'}
                  </button>
                </div>
                {#if picked === provider.id}
                  <div class="mt-2.5" transition:slideDown>
                    <Field class="gap-2">
                      <FieldLabel class="sr-only">API key</FieldLabel>
                      <div class="flex gap-2">
                        <PasswordInput bind:value={pickedKey} autoComplete="off" class="relative block min-w-0 flex-1">
                          <PasswordInputControl
                            class="field w-full pr-10"
                            placeholder="{provider.name} API key"
                            aria-label="{provider.name} API key"
                          />
                          <PasswordInputToggle
                            aria-label="Show API key"
                            class="ui-press absolute top-1/2 right-1 grid size-8 -translate-y-1/2 place-items-center rounded-lg text-fg-3 hover:text-fg-1"
                          >
                            {#snippet children(state)}
                              {#if state.visible}<EyeOff class="size-4" />{:else}<Eye class="size-4" />{/if}
                            {/snippet}
                          </PasswordInputToggle>
                        </PasswordInput>
                        <button
                          class="btn btn-pri ui-press shrink-0 max-sm:min-h-11"
                          disabled={loading || !pickedKey.trim()}
                          onclick={() => void saveKey(provider.id)}
                        >
                          Save key
                        </button>
                      </div>
                      <FieldDescription>Stored on the daemon for this provider only.</FieldDescription>
                    </Field>
                  </div>
                {/if}
              </li>
            {/each}
            {#if addable.length === 0}
<li class="list-none px-4 py-4 sm:px-6">
                <EmptyState icon={Search} title="No provider matches." description="Try a different search to see available providers." actionLabel="Clear search" onaction={() => (search = '')} />
              </li>
            {/if}
          </ul>
        </ScrollList>
      </div>
    </div>
</section>

{#snippet providerFlow(provider: ProviderView, flow: LoginView | null)}
  {#if flow}
    <div
      class="mt-3 rounded-xl border border-border/70 bg-surface-0/60 p-3 shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]"
      transition:slideDown
    >
      <div class="flex items-center justify-between gap-3">
        <div class="text-[13px] font-medium">
          {#if flow.state === 'running'}Waiting for sign-in
          {:else if flow.state === 'succeeded'}Signed in
          {:else if flow.state === 'canceled'}Login canceled
          {:else}Login failed{/if}
        </div>
        {#if flow.state === 'running'}
          <button class="btn btn-ghost btn-sm ui-press" onclick={() => void cancelFlow(provider.id)}>Cancel</button>
        {:else}
          <button class="btn btn-ghost btn-sm ui-press" onclick={() => void dismiss(provider.id)}>Dismiss</button>
        {/if}
      </div>

      {#if flow.state === 'running'}
        {#if provider.id === 'openai-codex'}
          <p class="mt-2 text-[13px] text-fg-4">
            Open
            <a class="text-fg-1 underline decoration-border-strong underline-offset-2" href={codex?.verificationUri} target="_blank" rel="noreferrer">
              {codex?.verificationUri}
            </a>
            and enter this code.
          </p>
          <code class="mt-2 block w-fit rounded-lg border border-code-border bg-code-bg px-3 py-1.5 font-mono text-[15px] tracking-wider text-fg-1">
            {codex?.userCode}
          </code>
          {#if codex?.expiresAt}
            <p class="mt-1.5 text-[12px] text-fg-4">Expires {new Date(codex.expiresAt).toLocaleTimeString()}.</p>
          {/if}
        {:else if provider.id === 'claude'}
          {#if claude?.url}
            <p class="mt-2 text-[13px] text-fg-4">
              Open
              <a class="text-fg-1 underline decoration-border-strong underline-offset-2" href={claude.url} target="_blank" rel="noreferrer">the Claude sign-in page</a>
              and approve access. Then paste the code it shows.
            </p>
            <div class="mt-2 flex gap-2">
              <Input class="field min-w-0 flex-1" placeholder="Paste code" bind:value={code} />
              <button class="btn btn-pri ui-press" disabled={loading || !code.trim()} onclick={() => void completeClaude()}>
                Complete
              </button>
            </div>
            {#if cliStatus(claude.output)}
              <p class="mt-1.5 truncate text-[12px] text-fg-4">{cliStatus(claude.output)}</p>
            {/if}
          {:else}
            <p class="mt-2 text-[13px] text-fg-4">Waiting for the CLI to print the sign-in link…</p>
          {/if}
        {:else if login?.url}
          <div class="mt-2 flex flex-wrap items-center gap-2">
            <a class="btn btn-outline ui-press" href={login.url} target="_blank" rel="noreferrer">Open sign-in page</a>
            <button class="btn btn-ghost ui-press" onclick={() => void copy()}>{copied ? 'Copied' : 'Copy link'}</button>
          </div>
          <p class="mt-2 text-[13px] text-fg-4">
            After signing in, the browser lands on a <code class="rounded bg-surface-3 px-1 py-0.5 font-mono text-[11px]">127.0.0.1</code> address that does not
            load on a remote machine. Paste that address here.
          </p>
          <div class="mt-2 flex gap-2">
            <Input class="field min-w-0 flex-1" placeholder="http://127.0.0.1:…" bind:value={address} />
            <button class="btn btn-pri ui-press" disabled={loading || !address} onclick={() => void complete()}>
              Complete
            </button>
          </div>
        {:else}
          <p class="mt-2 text-[13px] text-fg-4">Waiting for the server to print the sign-in link…</p>
        {/if}
      {:else if flow.state === 'succeeded'}
        <p class="mt-2 text-[13px] text-fg-4">Tier {flow.tier || 'unknown'}. The Account is ready for Sessions.</p>
      {:else if flow.error}
        <p class="mt-2 text-[13px] text-status-failed">{flow.error}</p>
      {/if}
    </div>
  {/if}
{/snippet}
