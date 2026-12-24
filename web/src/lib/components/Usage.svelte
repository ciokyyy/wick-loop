<script lang="ts">
  import Brand from './Brand.svelte';
  import UsageWindow from './UsageWindow.svelte';
  import EmptyState from './EmptyState.svelte';
  import Activity from '@lucide/svelte/icons/activity';
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import type { ProviderView, UsageView } from '$lib/api/types';

  let providers = $state<ProviderView[]>([]);
  let values = $state<Record<string, UsageView>>({});
  let error = $state('');
  let loading = $state(true);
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
      const nextProviders = (await api.listProviders()).filter(
        (provider) => provider.signedIn || provider.auth === 'login'
      );
      const nextValues: Record<string, UsageView> = {};
      await Promise.all(nextProviders.filter((provider) => provider.signedIn).map(async (provider) => {
        try {
          nextValues[provider.id] = await api.providerUsage(provider.id, force);
        } catch {
          nextValues[provider.id] = { windows: [], balance: null, error: 'Usage could not be read. Try refreshing.' };
        }
      }));
      providers = nextProviders;
      values = nextValues;
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
      refreshed = Date.now();
    }
  }

  onMount(() => void refresh());
</script>


<section class="flex flex-col gap-6 p-4 [--brand:var(--accent-global)] [--brand-strong:var(--accent-global-strong)] [--ring:var(--accent-global)] sm:gap-7 sm:p-6">
    <div class="flex min-h-11 items-center justify-between gap-3 rounded-2xl border border-border/80 bg-surface-1/85 px-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:px-6">
      {#if loading && providers.length === 0}
        <span class="skeleton-shimmer h-3.5 w-48 rounded" aria-hidden="true"></span>
      {:else}
        <span class="text-[13px] text-fg-4 tabular-nums">
          {refreshed ? `Refreshed ${ago(refreshed)} · cached 60 s` : 'Usage is not loaded yet · cached 60 s'}
        </span>
      {/if}
      <button class="btn btn-outline ui-press shrink-0" disabled={loading} onclick={() => void refresh(true)}>
        {loading && providers.length > 0 ? 'Refreshing…' : 'Refresh'}
      </button>
    </div>

    {#if error}
      <p class="rounded-2xl border border-status-failed/40 bg-status-failed/10 px-4 py-3 text-[13px] text-failed-fg" role="alert">{error}</p>
    {/if}

    {#if loading && providers.length === 0}
      <div class="grid gap-6" role="status" aria-label="Loading usage">
        {#each [0, 1] as _}
          <div class="rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
            <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-3 sm:px-6">
              <div class="flex min-w-0 items-center gap-2">
                <span class="skeleton-shimmer size-5 rounded-md"></span>
                <span class="skeleton-shimmer h-3.5 w-28 rounded"></span>
                <span class="skeleton-shimmer h-3 w-16 rounded"></span>
              </div>
              <span class="skeleton-shimmer h-5 w-16 rounded-full"></span>
            </div>
            <div class="grid gap-2 border-t border-border/60 px-4 pb-4 pt-3 sm:px-6">
              <div class="flex items-center justify-between gap-3">
                <span class="skeleton-shimmer h-3 w-24 rounded"></span>
                <span class="skeleton-shimmer h-3 w-10 rounded"></span>
              </div>
              <span class="skeleton-shimmer h-1.5 w-full rounded-full"></span>
              <div class="flex items-center justify-between gap-3 pt-1">
                <span class="skeleton-shimmer h-3 w-24 rounded"></span>
                <span class="skeleton-shimmer h-3 w-10 rounded"></span>
              </div>
              <span class="skeleton-shimmer h-1.5 w-full rounded-full"></span>
            </div>
          </div>
        {/each}
        <span class="sr-only">Loading usage…</span>
      </div>
    {:else if providers.length > 0}
      <div class="grid gap-6 fade-in">
        {#each providers as provider (provider.id)}
        {@const usage = values[provider.id]}
        {@const flag = badge(provider)}
        <div class="rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="flex min-h-12 items-center justify-between gap-3 px-4 py-3 sm:px-6">
            <div class="flex min-w-0 items-center gap-2">
              <Brand id={provider.id} size={20} />
              <span class="truncate text-[13px] font-semibold text-fg-1">{provider.name}</span>
              <span class="shrink-0 text-[12px] text-fg-4">
                {subscription(provider.id) ? 'Subscription' : 'API key'}
              </span>
            </div>
            <span class="flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium {flag.pill}">
              <span class="size-1.5 rounded-full {flag.dot}"></span>
              {flag.text}
            </span>
          </div>

          <div class="border-t border-border/60 px-4 pb-4 pt-2 sm:px-6">
            {#if !provider.signedIn}
              <p class="py-2 text-[13px] text-fg-4">
                Not connected.
                <a class="font-medium text-[var(--accent-global)] underline decoration-[var(--accent-global)]/40 underline-offset-2 hover:decoration-[var(--accent-global)]" href="/providers">Connect it on Providers</a>
                to read usage.
              </p>
            {:else if usage?.error}
              <p class="py-2 text-[13px] text-fg-4" role="status">{usage.error}</p>
              <a class="mb-1 inline-block py-1 text-[13px] font-medium text-[var(--accent-global)] underline decoration-[var(--accent-global)]/40 underline-offset-2 hover:decoration-[var(--accent-global)]" href="/providers">Open Providers</a>
            {:else if usage}
              {#each usage.windows as window}
                <UsageWindow {window} />
              {/each}
              {#if usage.balance}
                <p class="pt-1.5 text-[18px] font-semibold tabular-nums">
                  {usage.balance.currency} {usage.balance.remaining.toFixed(2)} remaining
                </p>
                <p class="text-[12px] text-fg-4">Balance read from the provider.</p>
              {/if}
            {:else if loading}
              <div class="grid gap-2 py-2" aria-hidden="true">
                <span class="skeleton-shimmer h-3 w-24 rounded"></span>
                <span class="skeleton-shimmer h-1.5 w-full rounded-full"></span>
              </div>
            {/if}
          </div>
        </div>
      {/each}
      </div>
    {/if}

    {#if providers.length === 0 && !loading && !error}
      <EmptyState
        icon={Activity}
        title="No usage providers"
        description="No providers reported by the daemon. Connect one on Providers to see usage."
        actionLabel="Check again"
        onaction={() => void refresh(true)}
      />
    {/if}
</section>
