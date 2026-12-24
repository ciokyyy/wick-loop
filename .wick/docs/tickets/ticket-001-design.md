# Ticket 001 design: validation harness

- Status: In review (Wickety Split to confirm the calls marked **new**)
- Request: [ticket-001.md](ticket-001.md). Audit: [ticket-001-audit-opus.md](ticket-001-audit-opus.md)
- Date: 2026-12-24. Repo at `0785422`.

## Overview

Four small tools, built in order: a canary that proves a test can fail, a wider `wick digest`, a task runner that compares two configurations, and a memory table. No daemon behaviour, default or prompt changes. The first default put to the test is the Muse Ember overlay from `cd729b1`.

## The problem

Model switches, prompt overlays and fold settings ship without a measurement. The event log already holds most of the numbers, but nothing adds them up, nothing says whether a task succeeded, and nothing proves that a green test checks anything.

## Joint calls

Sebastian delegated these on 2026-12-24. Settled in the reply to the audit unless marked **new**.

| # | Call | Reason |
|---|---|---|
| J1 | Order: canary, report, task runner, memory table. One design, four local tickets. | The canary needs no model and guards the code that produces the later numbers. |
| J2 | First default to test: the Ember overlay (`model.muse-ember` and `nudge.model.muse-ember`). | It is on for the default model everywhere, unmeasured, and can be switched with two files. Folding is next (`inject_nudge`), because summaries are 27% of the estimated context. |
| J3 | Ember 1.1 only. | Sebastian made it the default everywhere. |
| J4 | **New.** Run the A/A check and the overlay comparison together, as three interleaved arms. | My earlier plan ran A/A first and reused it. Provider speed drifts over hours, and interleaving cancels that. Same 72 runs. A stop point after the first 24 replaces "A/A, then decide again". |
| J5 | **New.** Budget: stop at $5 of priced usage per experiment. Expected: about $1.40. | See the correction below. |
| J6 | **New.** Wall time and cost are equal decision numbers. An arm wins on either one if the other is not worse. | Sebastian puts waiting first, and the corrected price shows quota is hardly at stake. This replaces "cost decides, wall time guards". |
| J7 | **New.** The canary rule goes in the repository's `AGENTS.md`, not in the Worker and reviewer prompts. | Those prompts ship to every Project; `scripts/canary` exists only here. The standards reviewer already reads `AGENTS.md`. |
| J8 | Wickety Split picks 8 tasks and 2 held-back ones; Opus checks them. Ember sees none of them. | Ember builds the runner and is the model under test. |
| J9 | A missing `canary:` line is a finding, not a blocker, for two weeks after slice 1 merges. | Collect data on how often it is missing or vacuous first. |
| J10 | Drop #17 and #20. Move #19 to the UI work. Park #1 and the #13 fold replay. | Reasons and reopening conditions are in the audit. |

**Correction to the budget.** I told Wickety Split that a comparison costs up to $7. That priced every input token as uncached. The catalogue lists `opencode-go/muse-ember-1.1` at $0.07 input, $0.002 cached input and $0.35 output per 1M tokens. The 13 Ember Sessions in the live store used 199.2M input tokens (95.5% cached) and 2.3M output tokens, which is **$1.81 in total**. 72 runs at the median main Session (2.1M input tokens, all models) are about 150M tokens, or about $1.40. That is about 2% of the $60 monthly pool, if the pool is charged at catalogue prices; I could not check that. Model time is the larger cost: 72 runs at the 3.7-minute median are about 4.5 hours.

Of that $1.81, output is 45%, uncached input 34% and cached input 21%. So a change that only trims cached context saves little on Ember.

**What still goes to Sebastian:** any change to a shipped default, with the table row as evidence, and any experiment expected to pass $5.

## Goals

- A vacuous test is caught before a reviewer sees it.
- One command shows where tokens, model time and cost went across Sessions.
- One command compares two configurations on tasks with a hidden check, and says "win", "loss" or "no difference shown" by a rule fixed in advance.
- A default change names a measurement or says `unmeasured`.

## Non-goals

- Suite-wide mutation testing, a results UI, per-Session feature switches, a second model.
- Fold replay, web fetch benchmark, UI replay, spawn budget signal, pruning of tools or prompts.
- Any change to a default. The harness only produces evidence.

## Open questions

None block slices 1 and 2. For Sebastian: `GLOSSARY.md` places design docs and Issues under `.wick/docs/specs/<slug>/`, but he asked for these in `.wick/docs/tickets/`. This design follows him. He can keep the exception or ask for a move.

## Critical user journeys

### CUJ 1: a Worker proves a test
- Given: a finished, uncommitted change with a new test, and no build running in the checkout
- When: the Worker runs `scripts/canary` on the guarded line
- Then: it prints one `canary: caught ...` line for the submit report, and the file is byte-identical to before

### CUJ 2: a vacuous test
- Given: a test that passes whatever the code does
- When: the same command runs
- Then: it prints `canary: missed ...` and exits 1

### CUJ 3: where did the tokens go
- Given: Sessions in the data root
- When: someone runs `wick digest --limit 200 --out <dir>`
- Then: `index.md` opens with totals: share by component, model time, cost, tool counts

### CUJ 4: test a default
- Given: an experiment file with arms A1, A2 and B
- When: `bun scripts/bench.ts run <file>` finishes
- Then: `bench.ts report` prints per-arm numbers and the verdict, ready to paste into `.wick/docs/measurements.md`

## Technical plan

### Slice 1: `scripts/canary`

A bun script, like `scripts/wire-prefix-diff.ts`.

```
scripts/canary --file <path> --line <n> --with <text> (--rust <package> <filter> | --web <test file>)
scripts/canary --recover
scripts/canary --selftest
```

`--with ''` blanks the line. Steps:

1. Refuse if a leftover backup exists for this checkout, or if a `cargo`, `cargo-nextest`, `rustc`, `mitts` or `vitest` process has its working directory inside it.
2. Run the test. It must be green.
3. Save the original bytes, file mode and SHA-256 in `~/.local/state/wick-canary/<hash of the checkout path>/`, then write the broken line.
4. Run the test again and classify the result.
5. Restore, verify the hash, delete the backup. This also runs on SIGINT, SIGTERM, SIGHUP and errors.
6. Run the test once more. It must be green.

| Result of step 4 | Rust (`cargo nextest run -p <package> <filter>`) | Web (`bunx vitest run <file> --reporter=json`) | Verdict | Exit |
|---|---|---|---|---|
| A test failed | exit 100 and the summary line counts at least 1 `failed` | `numFailedTests` is 1 or more | `caught` | 0 |
| Still green | exit 0 | exit 0 | `missed` | 1 |
| Anything else: build error, import error, timeout, no tests, not green in step 2 or 6 | any other code, or only `timed out` | `numFailedTests` is 0 with a non-zero exit | `invalid` | 2 |

The last line of output is the record: `canary: <verdict> <file>:<line> <test target> <first 12 of the original hash>`.

Three rules the implementer must keep:

- **Do not restore the old modification time.** Cargo compares times. An old time on the restored file would leave the broken build in `target/` as current.
- **Never overwrite someone else's edit.** If the file no longer holds the bytes the canary wrote, leave the file and the backup alone, say so and exit 2.
- A SIGKILL cannot be caught. The backup stays, the next run refuses, and `--recover` restores under the same rule.

Each test run has a 300 s limit, because a Rust run may include a rebuild. The process check cannot see a build that starts later, so the dispatcher also keeps builders out of the checkout.

Rule for `AGENTS.md`, section Check: each new non-trivial behaviour gets one canary, at most three per ticket, run by the Worker when the change is finished. Its line goes in the submit report. A missing or `missed` line is a standards finding, not a blocker, until two weeks after merge.

### Slice 2: `wick digest`

No new flags. New facts in `crates/daemon/src/digest.rs`:

- **Per Session and subagent:** model time (sum of `durationMs`, with "n of m requests timed", since old archive rows lack it), cost, share by component (sum of `breakdown`), and the first request's system and tool-definition tokens.
- **In `index.md`, first section, over all selected Sessions and their subagents:** the same totals, split into uncached input, cached input and output, plus calls per tool and the tools never called.

Sources and traps:

- Token split: reuse `api::usage::record_from`. It already derives uncached input.
- Cost: `ModelCostDto::cost_and_savings`, with prices from the catalogue snapshot. Make `load_snapshot` in `crates/api/src/models.rs` public; do not refresh the catalogue from a digest. A model without a price shows `unpriced` and is left out of the total, and the total says how many Sessions that is. Usage events do not name a model, so label it "at the Session's current model".
- `breakdown` is an estimate, about 25% under provider input. Print shares only, never its token counts.
- **Existing bug to fix:** `facts()` adds one tool call per `tool_started` event, but streamed updates repeat that event with the same id and an empty name. Keep one call per id, with the first `seq` and the first non-empty name.
- Tool counts come from finished calls plus nested calls in `<session>/exec/*.children.json` (`name`, `ms`, `status`). The list of never-called tools compares them with `wick_core::toolset::ALL`.

What existing readers see: more sections and fewer, correct tool calls. `ember-retro` reads this output as text, so nothing is renamed or removed.

### Slice 3: `scripts/bench.ts`

```
bench.ts verify                                      check every task
bench.ts run <experiment.json> [--only <task>] [--repeats <n>] [--held-back]
bench.ts report <results.jsonl>
bench.ts --selftest
```

```
experiment.json --> for each repeat, task, arm (rotating order)
                      |
                      v
   run dir: data/ config/ work/   -->  bwrap: wick daemon + pi  -->  model provider
                      |                         |
                      |                 events in data/sessions/
                      v                         v
               hidden check in bwrap  -->  one row in results.jsonl  -->  report
```

**Files.** Everything lives in `~/.local/share/wick-bench/`, outside git: `tasks/<name>/` and `held-back/<name>/`, and `runs/<experiment>/`. A task is:

- `task.json`: `commit` (the parent of the real fix) or `fixture` (a directory), `prompt`, `setup` (a shell command, for example `cd web && bun install --frozen-lockfile`), `minutes`.
- `check.sh`: runs in the work directory after the Session ends; exit 0 is success. `ANSWER_FILE` names the final assistant text, for question tasks.
- `reference.patch` or `reference.txt`: a known good result, for `verify`.

`verify` is the canary for tasks: the check must fail on the untouched directory and pass with the reference. A web check copies the real commit's test file over the agent's version first.

**Task set.** 4 small web fixes checked by vitest, 2 repository questions, 1 multi-file fixture edit, 1 long task that passes 75,000 tokens so that a fold nudge fires. History has 9 web commits titled `fix` with exactly one test file and at most 3 files, so there is enough to choose from. Prompts describe the symptom and do not quote the commit.

**One run.**

1. Create fresh `data/`, `config/` and `work/`. `work/` comes from `git archive` into a new repository with one commit. Run `setup`.
2. Copy the live `settings.json` and `models/catalogue.json` into `data/`, and `keys.json` into `config/` with mode 0600. Do not copy `mcp.json`. Then apply the arm: `settings` keys are merged into `settings.json`, `prompts` entries become files in `config/prompts/`.
3. Start one copied `wick` release binary on a free loopback port, inside the sandbox.
4. `POST /api/projects`, `POST /api/sessions` (title set, `opencode-go/muse-ember-1.1`, the live default effort), `POST /api/sessions/{id}/prompt`.
5. Follow the event files in `data/sessions/`. The run ends when every Session in that root has been idle for 20 s. Subtract those 20 s from wall time. Subagents share the root, so their cost is counted.
6. Over the limit (`minutes`, or 10M input tokens): cancel. It counts as a failure and keeps its cost.
7. Stop the daemon, run the check, append the row, delete `config/`.

**Sandbox.** The agent has a shell, and the fixes, the checks and old Sessions are all on this disk. `bwrap` is installed, and I tested this layout as root here: read-only `/`; empty `/root`, `/tmp`, `/home/projects` and `/opt/emberloop-rs`; then `~/.bun`, `~/.agents/skills` and the `pi` directory bound read-only, and the run directory bound read-write; environment cleared. In that probe the network worked, nested `bwrap` worked and the skills directory was not writable. `~/.local/share/wick-loop` is a symlink to `emberloop-rs`, so bind the real path and recreate the link. The check runs in the same sandbox with its task directory added read-only, because it executes code the agent wrote.

**Arms for the first experiment.** A1 and A2: live settings, no overrides. B: overrides for `model.muse-ember` and `nudge.model.muse-ember`, each holding only the line `# No model notes`. An empty file does not work: `PromptStore` treats blank text as "no override" and the default returns. Each row stores `SessionMeta.prompt_hashes`; the runner stops if A and B differ in anything other than those two ids.

**Row.** Experiment, arm, task, repeat, success, end reason (`idle`, `limit`, `error`), wall ms, model ms, calls, uncached, cached and output tokens, cost, prompt hashes, and SHA-256 of the binary, settings and task set. `run` skips rows that already exist, so it can resume. An `error` (daemon or provider failure, not a wrong answer) is retried once and then stops the experiment.

**Decision rule, fixed before the first run.** For each arm and repeat, compute cost per success and wall time per success over the 8 tasks. That gives 6 baseline values (A1 and A2, 3 repeats each) and 3 for B.

- *Better*: all 3 B values are below all 6 baseline values. *Worse*: all 3 are above. By chance alone each has a probability of 1 in 84.
- *Success guard*: B has at most 2 fewer successes out of 24 than the lower of A1 and A2.
- **Win**: guard holds, better on wall time or cost, and not worse on the other. **Loss**: guard fails, or worse on one and not better on the other. Everything else: **no difference shown**.
- A repeat with no success counts as the highest value.
- Before a win or loss is proposed as a default change, run the 2 held-back tasks on A1 and B, 3 repeats each (12 runs). They must point the same way.

**Stop point.** After repeat 1 (24 runs) look at the rows. Stop if A1 or A2 passes all or none of the tasks, if the long task never triggered a nudge, or if priced cost is on course to pass $5. Replace tasks and start again; do not mix the rows.

With 24 runs per arm the set shows only large effects. "No difference shown" is not proof that the overlay is useless. In that case the recommendation to Sebastian is to keep it and mark it `unproven`.

**Where results go.** One row per experiment in `.wick/docs/measurements.md`: date, wick version, model, arms, numbers, verdict, decision. Rule for `AGENTS.md`: a commit that changes `Settings::default`, a nudge constant or a default prompt text names its row or says `unmeasured`.

### Slice 4: `bench.ts memory`

Reuses the slice 3 launcher. For 1, 3 and 5 Sessions: start the daemon, prompt each Session with a one-word task, wait until idle, read PSS from `/proc/<pid>/smaps_rollup` for every descendant. Three repeats, median. Run it once without external MCP servers and once with the live `mcp.json` copied in.

- Report daemon, harness, `wick mcp`, Python REPL and external MCP servers apart, plus time from prompt to first event.
- Stop when `MemAvailable` falls below 1.5 GB. Swap is nearly full on this machine.
- Only Pi, because Ember runs on it. The result goes to `measurements.md` and names the largest cost per added Session.

## Alternatives considered

### Per-Session switches in the daemon (draft #2)
- Pros: arms could share one daemon. Cons: new settings, API and storage for a test tool.
- Rejected: two data roots already give two configurations with no daemon change.

### Rerunning recorded Sessions
- Pros: real work. Cons: Sessions store no base commit and no success signal.
- Rejected: recordings feed the digest only.

### Git worktrees and instructions in place of a sandbox
- Pros: simpler. Cons: `git log` or a `grep` in the live checkout finds the fix.
- Rejected: `bwrap` is one argument list and is already installed.

### `cargo-mutants`
- Pros: no script to write for Rust. Cons: a new dependency, one rebuild per mutant, no vitest support.
- Rejected: one chosen break per behaviour is cheaper and covers both languages.

## Risks & Limits

- **A broken line left in the checkout.** Backup outside the repository, restore on signals, hash check, refusal on leftovers, `--recover`.
- **Provider key in run directories.** Mode 0600, deleted after each run; `run` also deletes leftovers at start. The agent under test can read its key, as in any Session today.
- **Network is open in the sandbox.** An agent could look up the public repository. Reviewing the longest and the cheapest successful runs is the only defence.
- **Read-only skills.** `log_usage` cannot write in the sandbox, which keeps test runs out of the skill statistics. I did not check that a skill read still succeeds when that write fails. Slice 3 checks this first; if it fails, bind a copy of the skills directory instead.
- **Not identical to live use.** No external MCP servers, small tasks, one model. Results hold for that setup.
- **Load on this VPS.** One run at a time, no Rust task, no experiment while a build runs. A build during a run distorts wall time.
- **Shared quota.** Live Sessions use the same pool. A rate limit is an `error` row, not a failure.
- **Rollback.** Every slice is a script or extra report text. Reverting the commit is enough.

## Detailed implementation plan

One slice per ticket, in order. Each needs review before the next starts.

### Target files

#### 1. `scripts/canary` (Create), slice 1
- Scope: script
- Changes: the command above, with `--selftest`.

#### 2. `scripts/check`, `scripts/check-budget.tsv`, `.github/workflows/ci.yml`, `scripts/check-changed` (Modify), slices 1 and 3
- Scope: check
- Changes: run each selftest next to `wire-diff`, budget 5 s each. `check-changed` runs it when that script changes, as it does for `wire-prefix-diff.ts`.

#### 3. `AGENTS.md` (Modify), slices 1 and 3
- Scope: docs
- Changes: slice 1 adds the canary rule and the selftest to the Check section. Slice 3 adds the `measurements.md` rule and its selftest.

#### 4. `crates/daemon/src/digest.rs` (Modify), slice 2
- Scope: module
- Changes: the new facts and index section, and one call per tool id.

#### 5. `crates/api/src/models.rs` (Modify), slice 2
- Scope: module
- Changes: make `load_snapshot(path: &Path) -> Vec<ModelEntry>` public. Nothing else.

#### 6. `crates/daemon/tests/digest.rs` (Modify), slice 2
- Scope: test
- Changes: the cases listed below.

#### 7. `docs/architecture.md`, `docs/guide/getting-started.md` (Modify), slice 2
- Scope: docs
- Changes: one sentence each on the new totals, and that cost uses the Session's current model.

#### 8. `scripts/bench.ts` (Create), slices 3 and 4
- Scope: script
- Changes: `verify`, `run`, `report`, `--selftest`; slice 4 adds `memory`.

#### 9. `.wick/docs/measurements.md` (Create), slice 3
- Scope: docs
- Changes: the table header and the first row.

Not in the repository, and not for Ember: `~/.local/share/wick-bench/tasks/` and `held-back/` (Wickety Split writes, Opus checks). The runner is built and tested against its own selftest fixtures.

### Verification plan

- Build, tests, lint: `scripts/check-changed` while working, `scripts/check` before each merge.
- **Slice 1, `--selftest`**, with stub test commands in a temporary directory: caught; missed; build error is `invalid`; timeout is `invalid`; SIGTERM during the broken run restores the bytes; SIGKILL leaves a backup, the next run refuses, `--recover` restores; a foreign edit is not overwritten; the restored file has a new modification time.
- **Slice 1, live:** one real Rust test and one real vitest file are caught, and one deliberately vacuous test is missed.
- **Slice 2, tests:** repeated `tool_started` events with an empty name count once; priced, unpriced and mixed Sessions; a request without `durationMs`; nested calls counted; subagent usage in the totals.
- **Slice 2, live:** over the hot Sessions the shares match the audit (tool results 37.7%, summaries 26.8%, system 10.6%, tool definitions 4.2%) within 2 points. New Sessions explain a small drift.
- **Slice 3, `--selftest`:** the decision rule on fixed numbers (win, loss, no difference, failed guard, a repeat with no success), arm rotation, resume, and the prompt-hash check. No model calls.
- **Slice 3, live:** `verify` passes for all 10 tasks. In the sandbox, the live checkout, the tasks directory and old Sessions are not visible. One task on A1 and B completes, and only the two overlay hashes differ. Then the full experiment.
- **Slice 4, live:** the table for 1, 3 and 5 Sessions, with no processes left behind.
- **Canary on itself:** slices 2 to 4 each submit at least one `canary: caught` line, except where the only code is a bun script, whose selftest covers it.

## Reconcile

- J4, J5, J6 and J7 differ from what Wickety Split and I had settled or discussed. J5 and J6 follow from the corrected price. If Wickety Split objects to J6, the fallback is the settled rule: cost decides and wall time guards. Only the verdict function changes.
- The audit said the canary line would go in the Worker and reviewer briefs. J7 replaces that.
- The audit's `durationMs` figure is request time, so slice 3 measures wall time itself, from prompt to idle.
- Not done: no goldfish audit of this design, no build, no model run.

## Next steps

1. Wickety Split confirms or objects to J4 to J7.
2. Wickety Split dispatches slice 1 to Ember 1.1 max. Slice 2 can follow at once; neither depends on the tasks.
3. Wickety Split writes the 10 tasks while slices 1 and 2 are built. Opus checks them before slice 3 runs.
