# AGENTS.md — wick-loop

Project preamble: wick-loop is a Rust rewrite of Emberloop, started fresh and not a port. Tools are served over MCP, and one proxy owns everything on the model wire (billion context, Ponytail text, steering). Every harness plugs into both through one small trait. Phase 1 is `agy` only, with Projects, Sessions, `read`/`edit`/`bash`/`background`/`grep` and a trimmed copy of the Emberloop UI (SvelteKit, Tailwind v4, shadcn-svelte). The spec is the source of truth; implementation lives in `crates/` and `web/`.

Web tooling is bun: `bun`, `bunx` and `bun.lock` everywhere, never npm or another package manager. Every control in `web/` is a shadcn-svelte component over `bits-ui`: add one with `bunx shadcn-svelte add <name>` and use it as generated, never a native `<select>`-style widget or a hand-rolled one.

## DOX contract

- `AGENTS.md` files are binding work contracts for their subtrees. A path must stay understandable from its nearest `AGENTS.md` plus every parent above it.
- Read before editing: read this root, walk from the root to each target path, and read every `AGENTS.md` on each route, following the child index down. The nearest doc is the local contract; parents carry repo-wide rules. Never rely on memory of these docs.
- Update after editing: a change that moves purpose, ownership, contracts, structure, workflow, inputs, outputs, or permissions must update its nearest owning doc, plus affected parents and children, in the same task. Refresh every affected child index and delete stale text on the spot. Trivial edits with no contract change need no doc change, but the pass itself still happens.
- Hierarchy: this root states project-wide rules and indexes the top level; children own domain detail and their own index. Closer docs are more specific. No child may weaken this contract.
- Style: concise, current, operational. Broad rules live in parents, concrete names in children. Never duplicate a rule across docs; each rule has one home. No history, no obvious statements, no warnings for dead risks.
- Closeout: re-check changed paths against the chain, update the owning docs, refresh indexes, run the check when code changed.
- Guides for outside agents: a change that adds or alters behaviour an agent or user in another project sees (a tool, setting, endpoint, config key, UI feature) needs its page `docs/guide/<feature>.md` in the same task, written for a reader who has no checkout: what it is, how to use it, one working example. Add the page to `docs/guide/README.md`.
- Public docs: `docs/guide` is published at https://wick.cioky.dev/docs/ via `site/`, so guides must contain no secrets, private paths, internal-only notes or unfinished plans.

## Check

Agents use `mitts`, never bare `cargo`, for every direct Rust invocation on this host (`mitts build|check|test|clippy|fmt|run|bench|doc|coverage|llvm-cov`, and `mitts machete` (dispatches to cargo-machete); `deny` and `nextest` stay cargo — their mitts dispatch is broken on mitts 0.5.9 (cargo-deny gets empty metadata JSON, cargo-nextest rejects the mitts metadata shape), verified 2026-12-24; `mitts audit` has no equivalent — use `cargo deny check advisories`). mitts shares one artifact cache and an isolated target instead of a workspace `target/` that grows without bound (observed 51GB here): less disk, less RAM, faster warm builds; prune it with `mitts gc`. `scripts/check` remains the gate unchanged — its stages run through mitts too (`scripts/check-changed` and `scripts/release` likewise); CI on a fresh GitHub runner stays cargo, since no mitts is installed there and the shared-cache pressure is local to this host.

One command, `scripts/check`, is the repo check and must pass before any change is done. `.github/workflows/ci.yml` runs the same stages on a fresh checkout, except the Fallow complexity check and the time budgets (both are development-host checks). It runs:

- `mitts fmt --check`, `cargo deny check`, `mitts machete` and `scripts/check-comments` in parallel, then `mitts clippy --workspace --all-targets -- -D warnings` with the `[workspace.lints]` table (including `cognitive_complexity`, its threshold in `clippy.toml`); `scripts/check-comments` holds each Rust, web and script file to its whole-line `//` comment budget in `scripts/comment-budget.tsv` (absent file: 0). A comment that is a tautology, excuse or stale is deleted; a decision goes to `.wick/docs/adr/NNNN-<slug>.md`, see `vendor/ember/ember-comments/SKILL.md`. After deleting comments run `scripts/check-comments --update`, which only lowers budgets;
- the OpenAPI document is dumped, the TypeScript client regenerated, and `git diff --exit-code` passes; an unchanged client keeps its modification time; `scripts/gen-icons --check` confirms generated icons match `docs/logo.png`;
- a request-body differ's selftest, `bun scripts/wire-prefix-diff.ts --selftest`, which names the first differing byte and JSON path between two dumped `wire` bodies;
- the canary selftest, `bun scripts/canary --selftest`; every new non-trivial behaviour needs one `scripts/canary` line (at most three per ticket) in the submit report proving its test goes red for the right reason — green, break one line, red because the test failed, restore — and a missing or `missed` line is a standards finding, not a blocker, for two weeks after slice 1 merges;
- the bench selftest, `bun scripts/bench.ts --selftest`; a commit that changes `Settings::default`, a nudge constant or a default prompt text names its row in `.wick/docs/measurements.md` or says `unmeasured`;
- when `web/` is stale, `bun run build` (after `bun install --frozen-lockfile` if needed) runs first so `web/build/` is fresh and stamps `target/web-build.sha`, then `svelte-check --incremental` (which covers `tsc`), a blocking Fallow complexity check with the Go repo's thresholds, and the pooled Vitest suite (`isolate: false`, full worker count) run before Rust tests to avoid CPU contention; `crates/wick` embeds `web/build/` at compile time and `crates/wick/tests/web_bundle.rs` fails on a bundle older than `web/src`;
- `cargo nextest run --workspace` and `mitts test --doc` run with full worker threads;
- the slowest tests.

For a focused local loop, `scripts/check-changed` runs only the affected scopes: Rust packages resolved through `scripts/changed-packages` and their transitive dependents (including plugin crates), Web checks and build (including plugin UI code and fixtures, with related Vitest files or the full suite when shared web config changes), OpenAPI generation when `crates/api`, `crates/core` or `openapi.json` changed, icons, the wire-diff and canary selftests, and the comment budget. `--base <ref>` also diffs `<ref>...HEAD` plus working-tree and untracked files; `--dry-run` prints the detected scopes and exact commands. Shared workspace files (any `Cargo.toml`, `Cargo.lock`, `scripts/check`, `scripts/check-budget.tsv`, `.config/`, `clippy.toml`, `deny.toml`) fall back to the full check.

The check has a time budget (spec decision O): the full check is 3 minutes or less, a Rust-only `scripts/check-changed` loop run is 30 s or less, and runs that include Web checks report elapsed time without enforcing the loop budget. A slow test, a real sleep or a real harness in the check is a defect. No stage is skipped, softened with `|| true`, or guarded by "if the tool exists".

The web stage is skipped when `web/`'s input tree hashes the same as the green run before it, `web/build/` exists and holds no file older than a web source: same inputs, same result. A missing or stale build always runs it. Every other stage always runs.

A threshold is never raised to make a change pass; the function is split instead.

## Release and update

Everyone updates with `wick update`, in a Session or from a terminal: it only queues an orderly restart. Run `scripts/check`, then `scripts/release` to build the next version into `target/release-dist` (defaulting to the fast `release-fast` profile and cached `web/build`); `scripts/release --full` uses the full `release` profile, `scripts/release --publish` builds `release` and uploads it as the GitHub release `wick update` reads, and `scripts/release --web-only` hot-swaps the sidecar `web/` directory with no Rust compile or daemon restart. For a build not yet released, `wick update --file <binary>`. Do not stop the daemon to force the update. See `crates/daemon/AGENTS.md` for the update, resume, and verification contract.

## Test-first

All code is written test-first: a failing test that states the behaviour comes first, then the smallest code that passes it, then a refactor with the test green. A ticket's acceptance checkboxes become tests before any implementation, and a change without a test that failed first is not done. A bug fix starts with a test that reproduces it. Spikes (throwaway code that answers a question) are exempt, but their findings become fixtures and tests before the real code is written.

## Research first

When asked to develop something (a feature, ticket, subsystem or integration), do not start by writing code. First research online for existing tools, crates, libraries and prior art that could do the job or speed it up, using primary sources (repos, docs, crates.io or npm pages). Then report to the User, and wait for the User's decision before implementing:

- A table of candidates, each rated **0 to 10 for fit** to this project (the project rules and the spec decisions are the yardstick), with one line of reasoning, the last release date, maintenance status, and the cost of adopting it (dependency weight, build time, RAM, licence).
- A recommendation, including "build it ourselves" as a candidate when that rates higher.
- What could not be verified from a primary source, stated plainly.

Only after the User picks does implementation start, test-first. This does not apply to a bug fix, a refactor or a change that adds no dependency or tool, nor to a choice a spec decision has already fixed; it applies again when a spec decision is reopened.

## Project rules

- A harness is one implementation of the harness trait. It never composes model-facing text; the proxy and the one policy text own it. A new capability is declared once and read by every harness, never added as a per-harness branch.
- Plugins are compiled-in workspace crates on a Cordis-style Context tree. No dylib, WASM or runtime plugin loading until a second plugin author exists.
- Tools reach a harness over MCP only. The proxy never executes a workspace tool for a harness; it runs only its own pure tools (compress, decompress, search_context). The proxy crate has no tools dependency.
- A third-party stdio MCP server listed in `<config root>/mcp.json` is reachable only from the `execute` tool, never declared to a harness, and the proxy only adds its skill text when the daemon reports the code graph usable.
- Pre-0.1 releases are 0.0.x. Until v0.1, an update may drop Sessions and data-root layout without migration; that is not a defect and needs no compatibility code.
- No auth, loopback bind only. A non-loopback bind needs an explicit flag.
- Claude runs as the real `claude` binary through the proxy's `claude` route; the proxy forwards the client's own Authorization header in transit and never stores, logs or generates a token.
- Every agent commits its own finished work before it ends its turn or reports done: stage only the paths it changed, one commit per coherent change, check passing. Work left uncommitted is not done.

## Child DOX Index

Index paths are repo-relative. Every doc below is listed here or in the child it belongs to, and every entry must resolve to a file. An entry routes: it names what a subtree owns and when to open it, and keeps no rule that the child states.

- `specs/AGENTS.md` — the specs and the UI mock: phase 1 (agy, Sessions, core tools, one proxy), its tickets and acceptance run
- `crates/AGENTS.md` — Cargo workspace crates implementation
- `web/AGENTS.md` — SvelteKit SPA: Project screen, Session feed, image composer, model/context dialog, Settings
- `docs/guide/README.md` — index of the usage pages for agents and users in other projects, one per feature
