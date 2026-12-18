<script lang="ts">
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import { onMount } from 'svelte';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import { toast } from '@ui-sdk/svelte/toast';
  import { api } from '$lib/api';
  import type { FallbackLadder, Model, ModelRung, Settings, ToolKey } from '$lib/api/types';
  import { disablePush, pushSubscribed, sendTestPush } from '$lib/notify';
  import { pluginStore } from '$lib/plugins/store.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import Prompts from './Prompts.svelte';
  import ScrollList from './ui/scroll-list.svelte';
  import Button from './ui/button.svelte';
  import Slider from './ui/slider.svelte';
  import Switch from './ui/switch.svelte';

  let {
    settings: saved,
    models = [],
    saving = false,
    onsave
  }: {
    settings: Settings;
    models?: Model[];
    saving?: boolean;
    onsave: (settings: Settings) => void;
  } = $props();

  let settings = $state<Settings>({} as Settings);
  $effect.pre(() => {
    settings = { ...saved };
  });
  const dirty = $derived(JSON.stringify(settings) !== JSON.stringify(saved));
  const changes = $derived(Object.keys(settings).filter((key) => JSON.stringify(settings[key as keyof Settings]) !== JSON.stringify(saved[key as keyof Settings])).length);
  const change = (patch: Partial<Settings>) => {
    settings = { ...settings, ...patch };
  };
  const discard = () => {
    settings = { ...saved };
  };
  const save = () => {
    onsave(settings);
    toast.success('Settings saved');
  };
  const promptsEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.prompts'));
  const pushEnabled = $derived(pluginStore.loaded && pluginStore.isEnabled('plugin.push'));

  const levels = ['off', 'lite', 'full', 'ultra'];
  const percent = (n: number) => `${n}%`;
  const tokens = (n: number) => (n === 0 ? 'auto' : `${n.toLocaleString()} tokens`);
  const count = (n: number) => (n === 0 ? 'off' : String(n));

  const titleModels: Model[] = $derived([
    { id: 'openrouter/openrouter/free', label: 'OpenRouter Free', provider: 'openrouter', source: 'pi', kind: 'chat', efforts: [], image_input: false, context_window: 0, stale: false, updated_at: 0 },
    ...models.filter((model) => model.source === 'pi' && model.id !== 'openrouter/openrouter/free')
  ]);

  const subagents = [
    { key: 'spec_reviewer', name: 'Spec reviewer', description: 'Checks ticket requirements, missing work and scope creep.' },
    { key: 'standards_reviewer', name: 'Standards reviewer', description: 'Checks repository standards and code smells.' },
    { key: 'design_reviewer', name: 'Design reviewer', description: 'Checks a UI ticket against its prototype with screenshots; needs a model that reads images.' }
  ] as const;

  const tiers = [
    { key: 'smol', name: 'Smol tier', description: 'Fast, low-cost preset for simple worker and scout tasks.' },
    { key: 'mid', name: 'Mid tier', description: 'Balanced default preset when tier is omitted.' },
    { key: 'top', name: 'Top tier', description: 'Highest-capability preset for complex worker and scout tasks.' }
  ] as const;
  const rungIds = new WeakMap<ModelRung, number>();
  let nextRungId = 1;
  const rungKey = (rung: ModelRung) => {
    let id = rungIds.get(rung);
    if (id === undefined) {
      id = nextRungId++;
      rungIds.set(rung, id);
    }
    return id;
  };

  const updateRung = (ladder: FallbackLadder, index: number, patch: Partial<ModelRung>) =>
    ladder.map((rung, i) => {
      if (i !== index) return rung;
      const updated = { ...rung, ...patch };
      rungIds.set(updated, rungKey(rung));
      return updated;
    });

  const moveRung = (ladder: FallbackLadder, index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= ladder.length) return ladder;
    const next = [...ladder];
    [next[index], next[target]] = [next[target], next[index]];
    return next;
  };

  const removeRung = (ladder: FallbackLadder, index: number) =>
    ladder.length <= 1 ? ladder : ladder.filter((_, i) => i !== index);

  const addRung = (ladder: FallbackLadder): FallbackLadder => [
    ...ladder,
    { model: ladder[ladder.length - 1]?.model ?? settings.default_model, reasoning_effort: null }
  ];
  const labels: Record<string, string> = {
    brave: 'Brave search',
    exa: 'Exa search',
    jina: 'Jina reader',
    firecrawl: 'Firecrawl reader',
    parallel: 'Parallel reader',
    github: 'GitHub token (reads)'
  };
  let toolKeys = $state<ToolKey[]>([]);
  let drafts = $state<Record<string, string>>({});
  let toolError = $state('');
  let toolSaving = $state('');
  let subscribed = $state(false);
  let pushBusy = $state(false);
  let pushMessage = $state('');
  onMount(() => {
    void loadToolKeys();
  });
  $effect(() => {
    if (pushEnabled) void pushSubscribed().then((on) => (subscribed = on));
  });

  async function requestAlerts() {
    pushBusy = true;
    const result = await sendTestPush();
    pushMessage =
      result === 'ok'
        ? 'Test alert sent.'
        : result === 'denied'
          ? 'This browser blocked notifications.'
          : result === 'unsupported'
            ? 'This browser cannot show push alerts.'
            : 'The test alert could not be sent.';
    subscribed = await pushSubscribed();
    pushBusy = false;
  }

  async function silenceAlerts() {
    pushBusy = true;
    await disablePush();
    subscribed = false;
    pushMessage = '';
    pushBusy = false;
  }

  async function loadToolKeys() {
    try {
      toolKeys = await api.listToolKeys();
      toolError = '';
    } catch (cause) {
      toolError = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function saveToolKey(name: string) {
    toolSaving = name;
    try {
      await api.setToolKey(name, drafts[name] ?? '');
      drafts = { ...drafts, [name]: '' };
      await loadToolKeys();
    } catch (cause) {
      toolError = cause instanceof Error ? cause.message : String(cause);
    } finally {
      toolSaving = '';
    }
  }
</script>

<div class="flex flex-col gap-6 p-4 [--brand:var(--accent-global)] [--brand-strong:#7bb7fb] [--brand-fg:#090a0f] [--ring:var(--accent-global)] sm:gap-7 sm:p-6">
      <section class="grid gap-3" aria-labelledby="g-new">
        <h2 id="g-new" class="text-[14px] font-semibold text-fg-1">New sessions</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="px-4 py-3 sm:px-6">
            <ModelPicker label="Default model" {models} value={settings.default_model}
              onchange={(default_model) => change({ default_model })} />
          </div>
          <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            <div>
              <div class="text-[13px] text-fg-3">Ponytail level</div>
              <div class="text-[13px] text-fg-3">Starting level for new Sessions.</div>
            </div>
            <div class="seg" role="group" aria-label="Ponytail level">
              {#each levels as level (level)}
                <button
                  aria-pressed={settings.ponytail_default_level === level}
                  onclick={() => change({ ponytail_default_level: level })}
                >{level}</button>
              {/each}
            </div>
          </div>
        </div>
      </section>

      <section class="grid gap-3" aria-labelledby="g-access">
        <h2 id="g-access" class="text-[14px] font-semibold text-fg-1">Remote access</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="px-4 py-4 sm:px-6">
            <Field class="flex flex-col gap-1.5">
              <FieldLabel class="text-[13px] font-normal text-fg-2">Base URL</FieldLabel>
              <Input class="field font-mono text-[13px]" value={settings.base_url} placeholder="https://box.ts.net"
                onchange={(event) => change({ base_url: (event.currentTarget as HTMLInputElement).value })} />
              <FieldDescription class="text-[13px] leading-relaxed text-fg-4">
                The address a browser uses to reach the daemon. It builds share links, the OAuth callback for MCP server logins and the address every agent is told. Without it, logins are refused and agents get no address; share links fall back to this page's address.
              </FieldDescription>
            </Field>
          </div>
        </div>
      </section>

      <section class="grid gap-3" aria-labelledby="g-titles">
        <h2 id="g-titles" class="text-[14px] font-semibold text-fg-1">Session titles</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            <div>
              <div class="text-[13px] text-fg-3">Generate titles automatically</div>
              <div class="text-[13px] text-fg-3">Uses saved provider credentials. Retries until saved.</div>
            </div>
            <Switch label="Generate titles automatically" checked={settings.title_generation}
              onchange={(title_generation) => change({ title_generation })} />
          </div>
          <div class="px-4 py-3 sm:px-6">
            <ModelPicker label="Title model" models={titleModels} value={settings.title_model}
              onchange={(title_model) => change({ title_model })} />
          </div>
        </div>
      </section>
      {#if pushEnabled}
        <section class="grid gap-3" aria-labelledby="g-notifications">
          <h2 id="g-notifications" class="text-[14px] font-semibold text-fg-1">Notifications</h2>
          <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
            <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
              <div>
                <div class="text-[13px] text-fg-3">Alerts for this browser</div>
                <div class="text-[13px] text-fg-3">
                  {subscribed
                    ? 'A sound and a notice while the app is open, a system alert when it is closed.'
                    : 'Off. The app asks for permission when you turn this on.'}
                </div>
                {#if pushMessage}
                  <div class="text-[13px] text-fg-3">{pushMessage}</div>
                {/if}
              </div>
              <div class="flex shrink-0 gap-2">
                <Button disabled={pushBusy} onclick={() => void requestAlerts()}>Send test</Button>
                <Button disabled={pushBusy} onclick={() => void (subscribed ? silenceAlerts() : requestAlerts())}>
                  {subscribed ? 'Turn off' : 'Turn on'}
                </Button>
              </div>
            </div>
          </div>
        </section>
      {/if}

      <section class="grid gap-3" aria-labelledby="g-context">
        <h2 id="g-context" class="text-[14px] font-semibold text-fg-1">Context</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Pressure band" min={1} max={100} step={1} format={percent}
              hint="Share of the context window where the model gets a nudge to compress, every turn."
              presets={[60, 70, 80]}
              value={settings.max_context_limit} onchange={(max_context_limit) => change({ max_context_limit })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Emergency band" min={1} max={100} step={1} format={percent}
              hint="Share of the context window where large tool output gets cut short."
              presets={[90, 95, 98]}
              value={settings.emergency_threshold_percent}
              onchange={(emergency_threshold_percent) => change({ emergency_threshold_percent })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Pressure floor" min={0} max={20000} step={500} format={tokens}
              hint="Smallest saving a fold must make. Auto picks the value itself."
              value={settings.min_pressure_benefit_tokens}
              onchange={(min_pressure_benefit_tokens) => change({ min_pressure_benefit_tokens })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Preserved recent messages" min={0} max={50} step={1}
              hint="Newest messages that never fold."
              presets={[2, 4, 8]}
              value={settings.preserve_recent_messages}
              onchange={(preserve_recent_messages) => change({ preserve_recent_messages })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Tier 2 blocks" min={1} max={10000} step={100}
              value={settings.tier2_trigger} onchange={(tier2_trigger) => change({ tier2_trigger })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Slider label="Tier 3 blocks" min={1} max={10000} step={100}
              value={settings.tier3_trigger} onchange={(tier3_trigger) => change({ tier3_trigger })} />
          </div>
        </div>
      </section>

      <section class="grid gap-3" aria-labelledby="g-tools">
        <h2 id="g-tools" class="text-[14px] font-semibold text-fg-1">Tools and proxy</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            <div>
              <div class="text-[13px] text-fg-3">Billion context</div>
              <div class="text-[13px] text-fg-3">Compress, decompress and search the history through the proxy.</div>
            </div>
            <Switch label="Billion context" checked={settings.proxy_compression}
              onchange={(proxy_compression) => change({ proxy_compression })} />
          </div>
          <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            <div>
              <div class="text-[13px] text-fg-3">Inject tools</div>
              <div class="text-[13px] text-fg-3">Declare compress, decompress, search and status to the model.</div>
            </div>
            <Switch label="Inject tools" checked={settings.inject_tool}
              onchange={(inject_tool) => change({ inject_tool })} />
          </div>
          <div class="flex min-h-14 items-center justify-between gap-4 px-4 py-3 sm:px-6 max-sm:flex-col max-sm:items-stretch max-sm:gap-1.5">
            <div>
              <div class="text-[13px] text-fg-3">Inject nudges</div>
              <div class="text-[13px] text-fg-3">Ask the model to compress when a band is crossed.</div>
            </div>
            <Switch label="Inject nudges" checked={settings.inject_nudge}
              onchange={(inject_nudge) => change({ inject_nudge })} />
          </div>
          <div class="px-4 py-4 sm:px-6">
            <Field class="flex flex-col gap-1.5">
              <FieldLabel class="text-[13px] font-normal text-fg-2">Protected tools</FieldLabel>
              <Input class="field font-mono text-[13px]" value={settings.protected_tools.join(', ')} placeholder="comma separated, e.g. read, bash"
                onchange={(event) => change({
                  protected_tools: (event.currentTarget as HTMLInputElement).value
                    .split(',').map((name) => name.trim()).filter(Boolean)
                })} />
              <FieldDescription class="text-[13px] text-fg-3">Their results never fold.</FieldDescription>
            </Field>
          </div>
        </div>
      </section>

      <section class="grid gap-3" aria-labelledby="g-web">
        <h2 id="g-web" class="text-[14px] font-semibold text-fg-1">Web search and fetching</h2>
        <div class="divide-y divide-border/70 overflow-hidden rounded-2xl border border-border/80 bg-surface-1/85 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)]">
          <p class="px-4 py-3 sm:px-6 text-[13px] text-fg-3">
            API keys for search and page reading. Saved to the tool keys file; the tools read it on their
            next call. An empty value removes a key.
          </p>
          {#if toolKeys.length > 0}
            <ScrollList label="Search API keys" maxHeight="max-h-[280px]">
              <div class="divide-y divide-border">
                {#each toolKeys as key (key.name)}
                  <div class="flex flex-col gap-2 px-4 py-4 sm:px-6 sm:flex-row sm:items-end">
                    <Field class="min-w-0 flex-1">
                      <FieldLabel class="flex flex-wrap items-baseline gap-1 text-[13px] font-normal text-fg-3">
                        <span>{labels[key.name] ?? key.name}</span>
                        <span class="font-mono text-fg-4">{key.variable}</span>
                        <span>({key.set ? 'set' : 'not set'})</span>
                      </FieldLabel>
                      <PasswordInput
                        value={drafts[key.name] ?? ''}
                        autoComplete="off"
                        class="relative mt-1 block"
                        onValueChange={(value) => (drafts = { ...drafts, [key.name]: value })}
                      >
                        <PasswordInputControl class="field w-full pr-10 max-sm:pr-12 font-mono text-[13px]"
                          placeholder={key.set ? 'Replace saved key' : 'Paste key'} />
                        <PasswordInputToggle
                          aria-label={`Show ${labels[key.name] ?? key.name} key`}
                          class="absolute top-1/2 right-1 grid size-8 max-sm:size-11 -translate-y-1/2 place-items-center rounded-lg text-fg-3 transition-colors hover:bg-surface-2 hover:text-fg-1"
                        >
                          {#snippet children(state)}
                            {#if state.visible}
                              <EyeOff class="size-4" aria-hidden="true" />
                            {:else}
                              <Eye class="size-4" aria-hidden="true" />
                            {/if}
                          {/snippet}
                        </PasswordInputToggle>
                      </PasswordInput>
                    </Field>
                    <Button class="shrink-0 max-sm:w-full" disabled={toolSaving === key.name || !(drafts[key.name] ?? '').trim()}
                      onclick={() => void saveToolKey(key.name)}>Save</Button>
                  </div>
                {/each}
              </div>
            </ScrollList>
          {/if}
          {#if toolError}
            <p class="px-4 py-3 sm:px-6 text-[13px] text-status-failed">{toolError}</p>
          {/if}
        </div>
      </section>

      {#if promptsEnabled}
        <div id="g-prompts"><Prompts /></div>
      {/if}

      <section class="grid gap-3" aria-labelledby="g-subagents">
        <h2 id="g-subagents" class="text-[14px] font-semibold text-fg-1">Sub-agents</h2>
        <p class="px-1 text-[13px] text-fg-3">Ordered fallback ladders for reviewers and subagent tiers. Transient errors retry up to twice before escalating to the next rung.</p>
        {#snippet ladderEditor(prefix: string, ladder: FallbackLadder, onupdate: (next: FallbackLadder) => void)}
          <div class="flex flex-col gap-2.5">
            {#each ladder as rung, index (rungKey(rung))}
              {@const efforts = models.find((model) => model.id === rung.model)?.efforts ?? []}
              <div class="flex flex-col gap-2 rounded-xl border border-border/70 bg-surface-0/70 p-3">
                <div class="flex items-center justify-between gap-2">
                  <span class="text-[13px] font-medium text-fg-2">
                    {index === 0 ? 'Rung 1 · Primary' : `Rung ${index + 1} · Fallback`}
                  </span>
                  <div class="flex items-center gap-1">
                    <Button
                      class="px-2 py-1.5 text-[11px]"
                      aria-label={`Move ${prefix} rung ${index + 1} up`}
                      disabled={index === 0}
                      onclick={() => onupdate(moveRung(ladder, index, -1))}
                    ><ArrowUp size={12} /></Button>
                    <Button
                      class="px-2 py-1.5 text-[11px]"
                      aria-label={`Move ${prefix} rung ${index + 1} down`}
                      disabled={index === ladder.length - 1}
                      onclick={() => onupdate(moveRung(ladder, index, 1))}
                    ><ArrowDown size={12} /></Button>
                    <Button
                      class="px-2 py-1 text-[11px]"
                      aria-label={`Remove ${prefix} rung ${index + 1}`}
                      disabled={ladder.length <= 1}
                      onclick={() => onupdate(removeRung(ladder, index))}
                    >Remove</Button>
                  </div>
                </div>
                <ModelPicker
                  {models}
                  value={rung.model}
                  label={`${prefix} rung ${index + 1} model`}
                  onchange={(model) => onupdate(updateRung(ladder, index, { model, reasoning_effort: null }))}
                />
                {#if efforts.length}
                  <span class="text-[13px] text-fg-3">Reasoning effort</span>
                  <div class="seg flex-wrap" role="group" aria-label={`${prefix} rung ${index + 1} reasoning effort`}>
                    {#each [null, ...efforts] as option (option)}
                      <button
                        type="button"
                        aria-pressed={rung.reasoning_effort === option}
                        onclick={() => onupdate(updateRung(ladder, index, { reasoning_effort: option }))}
                      >{option ?? 'Default'}</button>
                    {/each}
                  </div>
                {:else}
                  <p class="text-[13px] text-fg-3">This model has no configurable reasoning effort.</p>
                {/if}
              </div>
            {/each}
            <Button
              aria-label={`Add ${prefix} fallback`}
              onclick={() => onupdate(addRung(ladder))}
            >Add fallback</Button>
          </div>
        {/snippet}
        <div class="grid gap-3 sm:grid-cols-2">
          {#each subagents as agent (agent.key)}
            <div class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6">
              <div>
                <h4 class="text-[13px] font-semibold text-fg-1">{agent.name}</h4>
                <p class="text-[13px] text-fg-3">{agent.description}</p>
              </div>
              {@render ladderEditor(agent.name, settings[agent.key], (next) => change({ [agent.key]: next }))}
              <p class="text-[13px] text-fg-3">The edit tool is unavailable. Shell and other tools remain available; this is not a sandbox.</p>
            </div>
          {/each}
        </div>
        <h4 class="px-1 pt-2 text-[13px] font-semibold text-fg-1">Worker and scout tiers</h4>
        <p class="px-1 text-[13px] text-fg-3">Presets selected by tier (smol, mid, top) when spawning or steering workers and scouts.</p>
        <div class="grid gap-3 sm:grid-cols-2">
          {#each tiers as tier (tier.key)}
            <div class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6">
              <div>
                <h4 class="text-[13px] font-semibold text-fg-1">{tier.name}</h4>
                <p class="text-[13px] text-fg-3">{tier.description}</p>
              </div>
              {@render ladderEditor(tier.name, settings.subagent_tiers[tier.key], (next) =>
                change({ subagent_tiers: { ...settings.subagent_tiers, [tier.key]: next } })
              )}
            </div>
          {/each}
        </div>
        <h4 class="px-1 pt-2 text-[13px] font-semibold text-fg-1">Goldfish reviewers</h4>
        <p class="px-1 text-[13px] text-fg-3">Ladders for goldfish reviewers. Use a model family different from your main model, so reviewers do not share its blind spots. Wick cannot enforce this. An empty ladder uses the matching subagent ladder.</p>
        <div class="grid gap-3 sm:grid-cols-2">
          {#each tiers as tier (tier.key)}
            <div class="flex min-w-0 flex-col gap-3 rounded-2xl border border-border/80 bg-surface-1/85 p-4 shadow-card shadow-[inset_0_1px_0_rgb(255_255_255/0.05)] sm:p-6">
              <div>
                <h4 class="text-[13px] font-semibold text-fg-1">Goldfish {tier.name.toLowerCase()}</h4>
                <p class="text-[13px] text-fg-3">{tier.description}</p>
              </div>
              {@render ladderEditor(`Goldfish ${tier.name.toLowerCase()}`, settings.goldfish_tiers[tier.key], (next) =>
                change({ goldfish_tiers: { ...settings.goldfish_tiers, [tier.key]: next } })
              )}
            </div>
          {/each}
        </div>
      </section>

  <div class="flex flex-wrap items-center gap-2">
    {#if dirty || saving}
      <span class="flex items-center gap-2 text-[12px] text-fg-3">
        <span class="h-1.5 w-1.5 rounded-full bg-status-needs" aria-hidden="true"></span>
        {dirty ? `${changes} unsaved ${changes === 1 ? 'change' : 'changes'}` : 'All changes saved'}{saving ? ' · Saving…' : ''}
      </span>
    {/if}
    <span class="flex-1"></span>
    <button class="btn ui-press max-sm:min-h-11" type="button" disabled={!dirty || saving} onclick={discard}>Revert</button>
    <button class="btn btn-pri ui-press max-sm:min-h-11 disabled:shadow-none" type="button" disabled={!dirty || saving} onclick={save}>Save changes</button>
  </div>
</div>
