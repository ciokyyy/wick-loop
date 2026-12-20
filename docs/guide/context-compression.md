---
title: Context compression
description: How Wick folds long Sessions into billion-context blocks, with nudges, preflight folds and ctx handles.
sidebar:
  order: 3
---

# Context compression

Long Sessions eventually exceed the model's context window. Wick's proxy keeps the conversation going by folding older turn ranges into summary blocks. The design follows the `billion-context` npm package: the proxy declares and runs the fold tools itself, the model chooses when to fold, threshold nudges ask it to, and one automatic preflight fold prevents overflow.

## What the model sees

The local proxy declares and executes four tools on the wire, so the harness never sees them:

- `compress`: fold turn ranges into spill blocks and replace them with summary turns.
- `decompress`: restore a folded block's original turns.
- `search_context`: search compressed blocks for text and return matching hits.
- `acp_status`: show context usage and the ranges currently foldable.

A call to `compress` takes a ranges list, each with `start` and `end` turn indices (`start` inclusive, `end` exclusive), a `summary` and an optional `topic`. A fold is the model's decision and the summary text is the model's own. A ref name is only a handle: keep the exact block id, path or number from the tool result.

Successful folds write originals to `<session>/spill/<block id>.json`. The visible turn keeps a deterministic marker line:

```text
📦 [acp] Compressed turns 12–40 into block b3
```

A successful `compress` is journaled with each range's summary replaced by `[archived to block bN; write full summary text when calling compress]`; a failed call keeps its full arguments, and a refused call is journaled as a `compress-refused` event. `decompress` restores a block from its spill file (`toFile` writes to a plain filename under the spill directory). `search_context` scores block summaries and turns and returns hits with snippets, marking restored blocks as inactive; it also lists hits in original text that is not in a block. Search before restoring: folded text is gone from the visible turn, and the summary is the only record until you decompress.

## Which ranges can fold

`compress` validates every range before changing anything. Bounds and a non-empty summary must hold for every range, or the call changes nothing. A range that cannot fold is withdrawn with a `Warning:` line while the other ranges fold; a batch whose ranges all fail is refused.

- Turn `0` is never offered.
- The latest user message stays verbatim and splits foldable runs; turns after it can still fold.
- Typed user messages of at most 8,000 tokens stay verbatim and end a foldable run (injected subagent reports, batch notices, background notices and retry steers do not count as typed).
- Protected content, a prior block summary, and the newest `preserve_recent_messages` turns (default `4`) end a run and never fold.
- A tool call whose result lands outside the range is rejected and the pair is never split.

## Nudges and thresholds

The model sees nudge text when a threshold fires. Nudge state is persisted to `nudge.json`:

- **First**: fires at `max(min(75000, window / 2), window / 10)` once there is compressible mass, because a fold restarts the provider cache from its first turn.
- **Pressure** and **emergency**: fire at `max_context_limit` and `emergency_threshold_percent`. The daemon's Settings defaults are `20` and `25` (percent of the window); `NudgeConfig::default` values are `75` and `95`. Both win over the first nudge and need a benefit of at least `max(5000, window / 100)` tokens; a nonzero `min_pressure_benefit_tokens` raises that floor.
- **Tier 2**: fires when active block summaries hold at least 35,000 tokens (re-armed after one growth step) or active blocks reach `tier2_trigger` (default `10`). It lists runs of adjacent summaries; until the next compress, a range made only of block summaries folds into one block.
- **Tier 3**: fires once when the active block count reaches `tier3_trigger` (default `20`), while under pressure.

After a successful fold the gate stays shut for the next nudge until 50,000 tokens of growth. Token counts are local estimates: a CJK character counts as one token and any other character as a quarter of a token (`ceil(n / 4)`).

Nudges only ask. One automatic fold exists as a backstop: if a request's input already exceeds the window before forwarding, the proxy folds the oldest foldable run itself and retries, up to four times. The block and spill file look like any other fold, and `decompress` restores it.

## Tuning

In **Settings -> Context** you can change **Pressure band**, **Emergency band**, **Pressure floor** (auto or a token count), **Preserved recent messages**, and **Tier 2 blocks** / **Tier 3 blocks**. In **Settings -> Tools and proxy** you can turn off **Billion context**, **Inject tools** (`compress`, `decompress`, `search_context` and `acp_status`), **Inject nudges**, and list **Protected tools** whose results never fold.

The same settings are stored in `settings.json` under keys such as `max_context_limit`, `emergency_threshold_percent`, `min_pressure_benefit_tokens`, `preserve_recent_messages`, `tier2_trigger`, `tier3_trigger`, `proxy_compression`, `inject_tool`, `inject_nudge` and `protected_tools`.

## Big tool output and `ctx:` handles

Oversized tool results are handled separately from folded turns. At arrival, a result too large for the context budget is spilled once to `<session>/spill/` and replaced by a deterministic `ctx:` placeholder computed once so the prompt cache stays valid. Read it back in pages with `read ctx:<id>:<start>-<end>`, and search it with `ctx_search` (BM25 over the spilled pages). The original stays in the spill file while the turn keeps the handle.

## Origin and scope

The folding state machine, `ctx:` handles and marker format follow the `billion-context` npm package (binary `bili`), version 0.1.212 with selected 0.1.218 changes: refused compressions are journaled as `compress-refused`, a bad range produces a `Warning:` line, and the range list states how many runs there are and asks for one range per line. Reference config names in that package are `maxContextLimit`, `emergencyThresholdPercent`, `minCompressRange` (`5000`), `nudgeGrowthTokens` (`50000`), `maxEstimateHoldRounds` (`2`), `compress.preserveRecentMessages`, `compress.protectedTools` and the `defaultCountTokens` rule.

Wick's phase-one compressor is native Rust (`NativeCompressor` behind the `Compressor` trait), with an optional proxy-backed compressor possible later. Two deviations from the package: the first nudge follows the window size rather than a fixed threshold, and folding runs natively rather than by supervising `bili`. Return value types and bounds follow `crates/proxy`; the full design is in [docs/architecture.md](../architecture.md).
