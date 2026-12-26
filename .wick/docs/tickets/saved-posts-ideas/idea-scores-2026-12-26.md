# Idea scores, 2026-12-26

All 22 drafts in [idea-drafts-pending.md](idea-drafts-pending.md), scored on merit against the code at `79bcb41`.
Reviewers: Opus 5.6 (final score) and three goldfish (fresh context, read-only, one third each).

## Result

| Band | Ideas |
|---|---|
| Above 9: promote to a ticket | **none** |
| Above 7, up to 9: needs Sebastian's recognition | **#6** (8.3), **#2** (7.5) |
| 7 or below: parked | the other 20 |

No ticket was created, because no idea passed 9. The best two ideas are already slices of Ticket 001. The drafts were written from an old map (`d085574`), and most describe gaps that are now partly or fully closed. Raising a score to fill the top band would defeat the threshold.

## Method

Overall = performance 35%, validation 20%, fit 20%, effort and risk 15%, evidence 10%. Every sub-score is 0 to 10 and higher is better, so a high "effort/risk" means small and safe. The brief fixed the order (performance first) but not the weights; these weights are my assumption. Scores rate the work that **remains** at HEAD, so a good idea that already shipped scores low on fit.

Measured for this report:

- `wick digest`, last 14 days, 76 top-level Sessions plus their subagents: 230.0M uncached, 4,830.2M cached and 50.0M output tokens. 95% of input is cached. Priced cost is $55.76; 108 Sessions have no price and are not in that sum.
- Estimated context shares in that window: tool results 36.5%, compression summaries 23.6%, tool calls 12.0%, images 10.8%, system 10.0%, tool definitions 3.7%, conversation 3.4%.
- Nested tool calls in the 24 hot Sessions that have them (864 `exec/*.children.json` files, taken early in this review): `websearch` 143 calls, 0 failed, p50 645 ms; `edit` 133 calls, 4 failed; `bash` 1,042 calls, 6 failed. A later pass found 6 URL reads, 0 failed.
- One process snapshot during the goldfish run: `agy_acp_server` about 277 MB and `localharness_external` 181 to 204 MB per agy Session, against 34 to 53 MB for `wick mcp` and 17 to 18 MB for its Python worker. RSS counts shared pages more than once.

Gains named below are expectations, not measurements, unless a number is given. The creators' repositories and claims were not re-checked on the web.

## Scores

| # | Idea | Score | Perf | Validation | Fit | Effort/risk | Evidence | Goldfish | Verdict | Ticket 001 |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | Web search/fetch benchmark | **4.2** | 3 | 6 | 3.5 | 5.5 | 4 | 4.6 | park | in Ticket 001 (gated) |
| 2 | Harness ablation mode | **7.5** | 7 | 10 | 5 | 8 | 8 | 5.3 | Sebastian decides | in Ticket 001 (slice 3) |
| 3 | Single-file HTML artifacts | **2.0** | 1 | 1 | 1 | 6 | 3 | 1.8 | park | - |
| 4 | Distill sessions into smol skills | **4.4** | 4 | 5 | 5 | 4 | 4 | 4.9 | park | - |
| 5 | Ratchet comment audit | **3.3** | 2 | 2.5 | 2 | 7.5 | 6 | 3.6 | park | - |
| 6 | Per-Session memory/startup benchmark | **8.3** | 8.5 | 8.5 | 8 | 8 | 8 | 7.3 | Sebastian decides | in Ticket 001 (slice 4) |
| 7 | Skill Loop | **5.1** | 5.5 | 6.5 | 5.5 | 4 | 2 | 5.7 | park | - |
| 8 | HAR-to-typed-client cache | **2.9** | 2.5 | 2 | 4 | 2 | 5 | 3.7 | park | - |
| 9 | Ghost-token audit | **5.4** | 5 | 6 | 3.5 | 7 | 7 | 5.1 | park | in Ticket 001 (slice 2, mostly shipped) |
| 10 | Verification canary | **4.3** | 1.5 | 8 | 0.5 | 8 | 9 | 4.0 | park | in Ticket 001 (slice 1, shipped) |
| 11 | Local serving profiles | **3.8** | 4 | 4.5 | 3 | 3.5 | 4 | 4.1 | park | - |
| 12 | Code-Mode audit for external MCP | **3.8** | 3 | 4 | 1.5 | 7 | 6 | 3.7 | park | - |
| 13 | Observation share + fold evaluation | **6.7** | 7 | 8.5 | 6 | 5 | 6 | 6.3 | park | in Ticket 001 (share shipped, fold replay parked) |
| 14 | Thought-trailer provenance | **3.3** | 1.5 | 1.5 | 5.5 | 6 | 4.5 | 3.4 | park | - |
| 15 | Progressive typeset answers | **2.8** | 2 | 1.5 | 2.5 | 5.5 | 5 | 3.1 | park | - |
| 16 | File-claim leases | **4.7** | 5 | 4.5 | 5.5 | 4.5 | 3 | 4.3 | park | - |
| 17 | Prefill-only offload for folds/titles | **2.0** | 1 | 3 | 0.5 | 4 | 3 | 3.2 | park | in Ticket 001 (dropped by audit) |
| 18 | Skill install gate | **3.4** | 1 | 2.5 | 5.5 | 6 | 5.5 | 3.7 | park | - |
| 19 | UI verification replay cache | **5.5** | 6 | 6 | 5.5 | 4 | 4.5 | 5.7 | park | in Ticket 001 (audit: move to UI work) |
| 20 | ripwire vs graph find | **3.6** | 2.5 | 5 | 1 | 7 | 5 | 4.9 | park | in Ticket 001 (dropped by audit) |
| 21 | Ledger-mode subagents | **5.4** | 5.5 | 6.5 | 5.5 | 4 | 5 | 5.6 | park | - |
| 22 | Hybrid semantic code search | **4.4** | 3.5 | 6 | 2.5 | 6.5 | 4.5 | 5.3 | park | - |

## Above 9: tickets created

None. No idea in Ticket 001 reached the "confirm as a must-have slice" level either.

## Above 7, up to 9: Sebastian's recognition

Ticket 001 was paused behind Ticket 002. The Ticket 002 fix is committed (`79bcb41`), so both decisions are about resuming.

### #6 Per-Session memory and startup benchmark: 8.3

**Decision: approve Ticket 001 slice 4 with its scope widened from Pi only to Pi, Claude and agy?** Recommended: yes, measurement only.

- Today: `79bcb41` measured cold `wick mcp` for 1/3/5 Sessions (tree 142/428/714 MB before, 77/229/380 MB after) and added a memory guard. Harness processes, external MCP servers and time to first event are still unmeasured. The idle reaper is `crates/daemon/src/idle.rs`; the Python worker already starts lazily (`crates/tools/src/execute.rs`), so that part of the draft is done.
- Why it matters: in the snapshot above, agy's own processes use roughly ten times the memory of `wick mcp`. A Pi-only table would miss that.
- Measure: PSS per process group, and prompt to first event, for 1/3/5 Sessions, as in the Ticket 001 design.
- Left out: the draft's spawn-budget signal. It is a feature, and it needs evidence first.
- Not above 9: it finds the cost but does not remove it, and the `wick mcp` share is already fixed.

### #2 Harness ablation mode: 7.5

**Decision: resume Ticket 001 slice 3, so that Wickety Split writes the 10 tasks and the first experiment (Muse Ember overlay on or off) can run?** Recommended: yes. The design expects about $1.40, with a $5 stop.

- Today: `scripts/bench.ts` (695 lines) exists but is uncommitted. The task directory `~/.local/share/wick-bench/` does not exist, and `.wick/docs/measurements.md` holds only a selftest row. No default has been tested yet.
- Why it matters: this is the only draft that can answer "did that change help?" with success, time and cost. It gates #7, #13, #21 and any pruning from #9.
- Per-Session switches from the draft stay rejected: two data roots give two configurations without a daemon change.
- Not above 9: no direct speed gain, and 24 runs per arm show only large effects.

## 7 or below: parked

### Inside Ticket 001

- **#13 Observation share and fold evaluation, 6.7.** The share is reported per request (`crates/proxy/src/context.rs`, `turn.rs`) and in total (`crates/daemon/src/digest.rs`). `crates/proxy/src/ctx.rs`, named in the draft, does not exist. The fold replay is a real gap: results and summaries are 60% of estimated context. It needs full request bodies, which are normally not kept. Reopen when slice 3 shows that folding costs success, time or money. First in line after #2.
- **#19 UI replay cache, 5.5.** `web/` has vitest under jsdom only, so the layout gap is real. It needs a browser and shares no code with the harness. Reopen inside the UI work, with a count of repeated model-driven checks.
- **#9 Ghost-token audit, 5.4.** Mostly shipped in `88f91d6`: first-request floor, shares, never-called tools, skill exposures against reads. System plus tool definitions is 13.7% of context and mostly cached, so pruning gains little. A floor alert alone does not justify a ticket.
- **#10 Verification canary, 4.3.** Shipped in `b09cbb3` as `scripts/canary`, wired into `scripts/check`, with the rule in `AGENTS.md`. The low score means "nothing left to build". Keep it.
- **#1 Web fetch benchmark, 4.2.** `crates/tools/src/readurl.rs` already falls through to Firecrawl, Parallel or Jina; only the browser step is a stub. The live sample shows no failures, although "completed" does not prove the content was useful. Reopen on a real failure rate.
- **#20 ripwire against graph find, 3.6.** Decision D11 in `specs/tool-fixes-and-lean-sessions/decisions.md` removed the graph server and lists a replacement as a non-goal. `find` has 67 direct calls in 14 days against 57,302 for `execute`.
- **#17 Prefill-only offload, 2.0.** False premise. The nudge gate is arithmetic (`crates/proxy/src/nudge.rs`), and the Session model writes the folds itself. Only titles make a separate call (`crates/daemon/src/titles.rs`).

### Not in Ticket 001

- **#21 Ledger-mode subagents, 5.4.** `crates/api/src/supervision/` has fresh goldfish and Workers but no capped ledger or test override. The authors' own figures show about 2.5 times the cost per pass. Test it with the slice 3 runner once that exists.
- **#7 Skill Loop, 5.1.** `skillstore.rs` logs use and `digest.rs` reports skill reads; no version or pass rate is kept. The savings claim is unverified. It needs the slice 3 runner first.
- **#16 File-claim leases, 4.7.** `crates/tools/src/edit.rs` already refuses a stale tag, or rebases when the anchors are untouched, so `edit` does not silently overwrite. `write.rs` does replace an existing Project file without a check. That is a small fix, not a lease system. Collisions are unmeasured.
- **#4 Distill sessions into skills, 4.4.** Tiers exist in `crates/api/src/state.rs`, but `digest.rs` is LLM-free by design and there is no local tier. Transfer to weaker models is unproven here.
- **#22 Hybrid semantic search, 4.4.** `find` is already a local ranked lexical search (`crates/tools/src/find.rs`), and new `find` modes are a recorded non-goal. A vector index adds build time, disk and stale answers.
- **#11 Local serving profiles, 3.8.** `crates/core/src/providers.rs` lists hosted providers and there is no local endpoint to profile. Reopen when one exists.
- **#12 Code-Mode audit, 3.8.** Mostly present: external servers are execute-only, `tools.search` and `tools.help` read cached tool lists (`crates/tools/src/execute.rs`), and the prompts teach batching. Only a byte count for external calls is missing.
- **#18 Skill install gate, 3.4.** No scanner exists, but wick also has no skill downloader to gate; `crates/tools/src/skills.rs` loads from disk. This is a safety idea with no speed gain, so these weights rate it low. Reopen if wick gains an install path.
- **#5 Comment audit, 3.3.** `scripts/check-comments` ratchets comments, and `specs/comments-audit/comments.md` already classified them: about 366 tautology lines. All whole-line comments in `crates/*/src` are 4.3% of the bytes, so the ceiling is low.
- **#14 Thought trailers, 3.3.** No commit link exists, but agents commit through `bash`, so nothing can enforce it. Decisions and rejected options already live in `decisions.md`.
- **#8 HAR client cache, 2.9.** `readurl.rs` has no per-site memory, but the sample holds 6 URL reads. High complexity and capture risk for a rare path.
- **#15 Typeset answers, 2.8.** Tables, charts and callouts already render as native DOM (`web/src/lib/markdown.ts`, `web/src/lib/openui/`). Only math and diagrams are missing.
- **#3 HTML artifacts, 2.0.** Conflicts with D1 in `specs/readable-specs/decisions.md`: the source stays Markdown with `openui` blocks. No speed or validation gain.

## Disagreements

**Opus against goldfish, more than 1.5 points: only #2** (7.5 against 5.3). The goldfish scored fit 2.5 because `scripts/bench.ts` "already implements" ablation. That file is uncommitted, has no tasks and has produced no result, so the useful part is still open. My evidence wins. If slice 3 were finished, 5.3 would be fair.

The goldfish have no shell. They named `b39ab7d` as HEAD, which is an older commit read from the reflog. Their file reads were of the current working tree, so the findings stand.

**Where Wickety Split may differ:**

- **#10**: high if scored as an idea, low if scored as remaining work. Settle which one counts before comparing.
- **#2 and #6**: could pass 9 if validation is weighted as high as performance.
- **#9 and #13**: could be higher from a repo map older than `88f91d6`.
- **#18**: higher if safety counts as its own criterion.
- **#21**: higher if a cheaper model tier counts for more than the extra calls.

## Side finding: `wick digest` can trip the memory guard

`wick digest --limit 5` peaked at 4,467 MB. `select()` in `crates/daemon/src/digest.rs` reads the events of all 406 matching Sessions and only then applies the limit. With `--since` over 14 days it peaked at 1,300 MB, because that filter runs before the read.

The guard from `79bcb41` kills a Session's `wick mcp` process tree above 2,048 MB. My first digest run, started inside `execute`, ended with `Connection closed` and a restarted `wick mcp`. The guard is the likely cause; I did not find its log line. Until this is fixed, pass `--since`.

Fix: sort and cut the list before reading events, then read one Session at a time. This is a defect in the Ticket 001 tooling, not one of the 22 ideas, so no ticket was opened. Fix it before slice 3 or 4 resumes.
