<script lang="ts">
  import Brand from './Brand.svelte';
  import UsageWindow from './UsageWindow.svelte';
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import { rise } from '$lib/motion';
  import type { ProviderView, UsageView } from '$lib/api/types';

  let providers = $state<ProviderView[]>([]);
  let values = $state<Record<string, UsageView>>({});
  let error = $state('');
  let loading = $state(false);
  let refreshed = $state<number | null>(null);

  const subscription = (id: string) => id === 'agy' || id === 'openai-codex' || id === 'claude';

  const badge = (provider: ProviderView) =>
    !provider.signedIn
      ? { dot: 'bg-fg-4', text: 'Off', pill: 'border-border-strong/60 bg-surface-2/70 text-fg-3' }
      : values[provider.id]?.error
        ? { dot: 'bg-status-needs', text: 'Needs attention', pill: 'border-status-needs/35 bg-status-needs/10 text-status-needs' }
        : { dot: 'bg-status-done', text: 'Ready', pill: 'border-status-done/30 bg-status-done/10 text-status-done' };

  function ago(at: number) {
    const minutes = Math.floor((Date.now() - at) / 60000);
    return minutes < 1 ? 'just now' : minutes === 1 ? '1 minute ago' : `${minutes} minutes ago`;
  }
  async function refresh(force = false) {
    loading = true;
    error = '';
    try {
      providers = (await api.listProviders()).filter(
        (provider) => provider.signedIn || provider.auth === 'login'
      );
      await Promise.all(providers.filter((provider) => provider.signedIn).map(async (provider) => {
        try {
          values[provider.id] = await api.providerUsage(provider.id, force);
        } catch {
          values[provider.id] = { windows: [], balance: null, error: 'Usage could not be read. Try refreshing.' };
        }
      }));
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
      refreshed = Date.now();
    }
  }

  onMount(() => void refresh());
</script>


<section
  class="h-full overflow-y-auto p-4 [--brand:var(--accent-global)] [--brand-strong:#7bb7fb] [--brand-fg:#090a0f] [--ring:var(--accent-global)] md:p-6"
  in:rise|global
>
  <div class="mx-auto flex max-w-[920px] flex-col gap-3">
    <div class="flex min-h-11 items-center justify-between gap-3 rounded-xl border border-border bg-surface-1/85 px-3 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.04)]">
      <span class="text-[12px] text-fg-3 tabular-nums">
        {refreshed ? `Refreshed ${ago(refreshed)} · cached 60 s` : 'Reading usage · cached 60 s'}
      </span>
      <button class="btn btn-outline ui-press shrink-0" disabled={loading} onclick={() => void refresh(true)}>
        {loading ? 'Refreshing…' : 'Refresh'}
      </button>
    </div>

    {#if error}
      <p class="rounded-xl border border-status-failed/40 bg-status-failed/10 px-3 py-2 text-[13px] text-failed-fg" role="alert">{error}</p>
    {/if}

    {#each providers as provider (provider.id)}
      {@const usage = values[provider.id]}
      {@const flag = badge(provider)}
      <div class="rounded-xl border border-border bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
        <div class="flex min-h-10 items-center justify-between gap-3 px-3.5 py-1.5">
          <div class="flex min-w-0 items-center gap-2">
            <Brand id={provider.id} size={20} />
            <span class="truncate text-[12px] font-semibold text-fg-1">{provider.name}</span>
            <span class="shrink-0 text-[10px] text-fg-3">
              {subscription(provider.id) ? 'Subscription' : 'API key'}
            </span>
          </div>
          <span class="flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium {flag.pill}">
            <span class="size-1.5 rounded-full {flag.dot}"></span>
            {flag.text}
          </span>
        </div>

        <div class="border-t border-border/70 px-3.5 pb-2.5 pt-1">
          {#if !provider.signedIn}
            <p class="py-2 text-[12px] text-fg-3">
              Not connected.
              <a class="font-medium text-[var(--accent-global)] underline decoration-[var(--accent-global)]/40 underline-offset-2 hover:decoration-[var(--accent-global)]" href="/providers">Connect it on Providers</a>
              to read usage.
            </p>
          {:else if usage?.error}
            <p class="py-2 text-[12px] text-fg-3" role="status">{usage.error}</p>
            <a class="mb-1 inline-block py-1 text-[12px] font-medium text-[var(--accent-global)] underline decoration-[var(--accent-global)]/40 underline-offset-2 hover:decoration-[var(--accent-global)]" href="/providers">Open Providers</a>
          {:else if usage}
            {#each usage.windows as window}
              <UsageWindow {window} />
            {/each}
            {#if usage.balance}
              <p class="pt-1.5 text-[18px] font-semibold tabular-nums">
                {usage.balance.currency} {usage.balance.remaining.toFixed(2)} remaining
              </p>
              <p class="text-[10px] text-fg-4">Balance read from the provider.</p>
            {/if}
          {:else}
            <p class="py-2 text-[12px] text-fg-3">Reading usage…</p>
          {/if}
        </div>
      </div>
    {/each}

    {#if providers.length === 0 && !loading}
      <p class="text-[12px] text-fg-3">No providers reported by the daemon.</p>
    {/if}
  </div>
</section>
