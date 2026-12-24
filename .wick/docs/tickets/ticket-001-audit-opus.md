# Ticket 001 audit (Opus)

Date: 2026-12-24. Repo at `ca8177c`. Input: `ticket-001.md` and drafts #1, #2, #6, #9, #10, #13, #17, #19, #20.
Method: read-only. Code, live event logs (108 hot Sessions, 14,438 usage events), `archive.db` (1,447 Sessions with usage events, 172,131 usage rows), `ps`. No builds, no browser, no model calls.

## Verdict

The direction is right. The ticket as written is too wide: it mixes instruments (#2, #6, #9, #10, #13) with features waiting for a gate (#1, #17, #20) and a browser tool (#19). Make it a sequence of four slices and drop or move the rest.

1. **Canary** (#10): a script that proves a test can fail.
2. **Report** (#9 and half of #13): `wick digest` prints data the event log already holds.
3. **Task runner** (#2): two daemon configurations, one fixed task set, one results table.
4. **Memory table** (#6, measurement half).

Drop #17 and #20. Move #19 to the UI work. Park #1 and the fold replay half of #13 until slice 2 or 3 gives a reason.

## Draft claims that the repo contradicts

| Draft | Claim | What the repo shows |
|---|---|---|
| #13 | Nothing reports the observation share | Every usage event carries it: `publish_usage_event` in `crates/proxy/src/turn.rs:1163` writes `breakdown` from `ContextBreakdown` (`crates/proxy/src/context.rs:13`). The web Context panel shows it. Only an aggregate across Sessions is missing. |
| #9 | Nothing reports which entries never fire | Partly wrong. Skill views are logged in `.agents/skills/.usage.jsonl`; nested tool calls are in `<session>/exec/*.children.json`. Nobody joins them to size. |
| #17 | Folds, the nudge gate and titles are generative calls to offload | The nudge gate is a pure state machine (`crates/proxy/src/nudge.rs`). A fold is a `compress` call the Session model writes itself; `compressor.rs` has no model client. Only titles are a separate call, and the configured title model is `openrouter/openrouter/free`. Nothing is left to offload. |
| #20 | Compare ripwire with graph `find` | The graph is being removed: decision D11 in `.wick/docs/specs/tool-fixes-and-lean-sessions/decisions.md`, seeding already stopped in `fde87e1`. A replacement code graph is a listed non-goal there. `find` has 3 calls among about 10,000 nested tool calls in hot Sessions. |
| #2 | Needs per-Session switches | Not needed for a first result. See slice 3. |

## Answers to the six questions

### 1. One ticket or a sequence? Smallest first slice?

A sequence of four Issues. The canary goes first. It needs no model calls and no daemon change, and it guards every later slice, including the code that will produce the numbers. The report goes second because its data already exists.

### 2. What to reuse

- **Per-request data:** usage events hold input, output, cached and cache-creation tokens, `breakdown`, `contextWindow` and `durationMs`. All 14,438 hot events have all of them. In the archive 142,487 of 172,131 rows have `durationMs`, so wall time has gaps there.
- **Report:** `crates/daemon/src/digest.rs` already sums usage, folds subagents into the parent and redacts. It ignores `breakdown`, `durationMs` and cost. Extend it; do not add a second reporter.
- **Cost:** `cost_and_savings` in `crates/api/src/models.rs:24`. It returns `None` for a model without a price, and `crates/api/src/usage.rs` prices with the Session's current model, so a Session that switched model is mispriced.
- **Ablation inputs:** `Settings` (`crates/api/src/state.rs:19`) has `proxy_compression`, `inject_tool`, `inject_nudge`, `max_context_limit` and more. `PromptStore` has file overrides. All enter through `prepare` in `crates/proxy/src/history.rs:160`.
- **Prompt identity:** `SessionMeta.prompt_hashes`.
- **Canary scope:** `scripts/changed-packages` and `scripts/check-changed`. Time limits: `scripts/check-budget.tsv`.
- **Request bodies:** `WICK_PROXY_DUMP` and `scripts/wire-prefix-diff.ts`.

Two traps when reading events:

- `tool_started` repeats with an empty name for each streamed argument update (289,936 such events in hot Sessions). Count `tool_finished`.
- `estimatedTokens` is 75% of provider input over hot Sessions. Use the breakdown for shares only and provider totals for every decision.

### 3. Task set

Synthetic runs over tasks taken from real commits. Recorded Sessions are not rerunnable: `SessionMeta` stores no base commit, and events do not hold request bodies. Use recordings for the report only.

First set, 8 tasks:

- 4 small web fixes from history, checked by vitest. They need no Rust build, which matters on this VPS.
- 2 repository questions with one checkable answer.
- 1 multi-file edit in a small fixture project.
- 1 long task that passes 75,000 tokens (`FIRST_NUDGE_TOKENS`), or folding is never exercised.

Rules against gaming:

- Export the parent commit with `git archive` into a new repository. In a normal worktree the agent can read the fix in `git log`.
- Keep the checks and expected answers outside the task directory, and run them after the Session ends.
- Hold back 2 extra tasks. Run them only to confirm a default change.
- Ember implements the harness and is also the default model, so Ember does not choose the tasks or write their checks.
- Replace a task when every configuration always passes or always fails it.

### 4. Metrics contract

| Role | Metric | Source |
|---|---|---|
| Gate | Task success: the hidden check exits 0 within the limits | runner |
| Decision | Cost per success: cost of all runs divided by successful runs | usage events |
| Shown | Uncached input, cached input, output, model calls, wall time | usage events |
| Separate | Memory (PSS), startup time | slice 4 only |

- Report cached and uncached input apart. Input is 95% cached, so a token share is not a cost share, and a fold that saves tokens can cost money by restarting the cache.
- Show USD only where the model has a price. Otherwise weight tokens by a fixed, written ratio.
- Run the same configuration against itself first (A/A). A difference smaller than the A/A spread is not a result.
- 8 tasks x 3 runs gives 24 runs per arm. At about 80% success that resolves only a drop of roughly 30 points. Success is therefore a guard against large damage; cost is what this set can measure.
- Change a default only when success is not visibly worse, cost per success beats the A/A spread, and the 2 held-back tasks agree.

### 5. Canary scope

One targeted break per change. No suite-wide mutation: the nextest stage alone has a 90 s budget, and every Rust mutant needs a rebuild.

- Input: file, line, replacement, and the test command for one crate or one vitest file.
- Pass means: green before, red with the break because a test failed, bytes restored and hash equal, green after. **A compile error is not red.** The script must tell the two apart, or a broken build counts as proof.
- Limits: one break for each non-trivial behaviour, at most 3 per Issue, a hard timeout per run.
- The draft's rule "never on a dirty tree" would stop it from ever running: a Worker's change is uncommitted when the check matters. Replace it with: save the original bytes outside the repo first, restore on exit and on signal, verify the hash, and refuse to start when a leftover backup exists.
- The break is visible to anyone else building in the same checkout. Run it when the Worker is finished and no other Session is building there.
- Record: one `canary:` line in the free-text `submit` report. No schema change. `reviewer.standards.md` already blocks missing tests; add that a new test without a canary line is a finding.

### 6. Where results live

- **Live Sessions:** `wick digest`.
- **Experiments:** raw rows as JSONL under the data root, and one committed table, `.wick/docs/measurements.md`: date, wick version, model, arms, numbers, decision.
- **Making defaults move:** a commit that changes `Settings::default`, a nudge constant or a pinned prompt names its row in that table, or says `unmeasured`. Reviewers check it. An ADR only when the decision is hard to reverse.
- **No UI** until someone has used the table to change a default twice.

## The slices

### Slice 1: canary
`scripts/canary` plus one line in the Worker and standards-reviewer briefs. Done when a deliberately vacuous test is caught, a real test passes, a compile error is reported as invalid, and a killed run leaves a recoverable file.

### Slice 2: report
Extend `wick digest` with share by component, first-request floor, model time, cost where priced, and tool and skill counts including nested calls. Done when it reproduces the figures below from the same event files.

| Share of estimated tokens | Hot Sessions | Archive |
|---|---|---|
| Tool results | 37.7% | 40.3% |
| Compression summaries | 26.8% | 22.8% |
| System | 10.6% | 8.9% |
| Tool definitions | 4.2% | 5.9% |

This already redirects two drafts. Resident summaries are the second largest component, and no draft looks at them; `tier2_trigger` 1000 and `tier3_trigger` 2000 look high enough that summaries are never folded again. The fixed floor that #9 wants to prune is about 15% and mostly cached, so pruning is lower value than it sounds.

### Slice 3: task runner
Each arm is its own daemon with its own `--data-root` and `--config-root`, so global settings are enough and no per-Session override is built. Fixture daemons already run this way on this machine. The runner creates a Session over the HTTP API, sends the prompt, waits, runs the hidden check and writes a row.

- Arms run one after the other, not in parallel.
- First experiment: A/A. Second: the Muse Ember model overlay and fold nudge from `cd729b1`, shipped today with no measurement I could find. Third: `inject_nudge` on or off.
- Leave out prompt pinning (off only differs when a prompt changes mid-Session), subagent roles (they change the task, not the proxy) and spill (its limits are constants, not settings).
- Size: 48 runs per comparison. The median main Session used 2.1M input tokens and 3.7 minutes of model time, so a comparison is roughly 100M input tokens, mostly cached, and about 3 hours of model time run one at a time. The runner needs a token ceiling per run and per experiment.

### Slice 4: memory table
Measure 1, 3 and 5 Sessions, not 10. The machine has 7.5 GB available and swap is 95% full. One agy Session with its helpers and three MCP servers measured about 750 MB RSS, so ten could exhaust it.

- Use PSS; summed RSS counts shared pages twice.
- Report the harness binary, `wick mcp`, the Python REPL and external MCP servers apart. In the agy sample the harness was about 465 MB, the external MCP servers about 230 MB and wick's own two processes about 50 MB.
- Leave out #6's spawn-budget signal. That is a feature, and it needs evidence from slice 3.

## Missing from the ticket

1. An A/A noise baseline. Without it, slice 3 produces vibes with decimals.
2. A success signal. Live Sessions have none; only the runner's hidden check gives one.
3. A spending ceiling.
4. A rule that links a changed default to a measurement.
5. Isolation of the answer from the agent under test.

## Parked, with the condition to reopen

- **#13 fold replay:** reopen if slice 3 shows folding costs success or money. It needs full request bodies, which are only kept under `WICK_PROXY_DUMP`; the fold blocks keep the folded turns, not the whole request. It also needs an unfolded-against-unfolded agreement rate, because the model does not repeat itself exactly.
- **#1 web fetch:** hot Sessions show 77 nested `websearch` calls against 4,244 `read` calls; I did not separate URL reads. Reopen if slice 2 shows a real failure rate.
- **#19 UI replay:** `web/` has 107 vitest files under jsdom, which has no layout, so the gap is real. It needs a browser and shares no code with these slices.

## Not checked

- Whether the runner can switch the skill catalog off through an empty config root.
- Which models in use have prices.
- Why two copies of the same MCP servers were running; the default scope is per project root.
- Side finding: many `smoke-app-*/server.py` fixture processes from daemon tests are still running with parent 1, about 13 MB each. They distort slice 4 until cleaned up.

## QUESTIONS FOR WICKETY SPLIT

1. **Sequence.** Do you accept canary, report, task runner, memory table as four Issues under one design? If Sebastian wants a visible number first, slices 1 and 2 can swap.
2. **Drops.** Do you agree to drop #17 and #20 and move #19 to the UI work? Did Sebastian want any of them for a reason the drafts do not state?
3. **First decision.** Which default does Sebastian most want settled: model choice, the new Ember overlay, folding, or the skill catalog? I propose the overlay.
4. **Primary number.** Is Sebastian short of money, subscription quota, or waiting time? I assumed money. If `opencode-go` is a flat subscription, the decision metric should be quota or wall time.
5. **Budget.** Is about 100M mostly cached input tokens per comparison acceptable? If not, name a ceiling and I will cut tasks before repeats.
6. **Models.** Ember only at first, or Ember and one other? Each added model repeats the full cost.
7. **Task authorship.** Who picks the 8 tasks and 2 held-back ones? I propose that you pick and I check, with the held-back ones hidden from Ember.
8. **Canary on a dirty tree.** Do you accept backup, restore and hash check in place of the draft's clean-tree rule?
9. **Enforcement.** Should a missing `canary:` line block a merge or only be a finding? I propose a finding for the first two weeks.
10. **Location.** `GLOSSARY.md` places spec Issues in `.wick/docs/specs/<slug>/issues/`. Should the agreed design move there, with `ticket-001.md` kept as the request?
