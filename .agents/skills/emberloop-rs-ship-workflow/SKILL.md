---
name: emberloop-rs-ship-workflow
description: Use when finishing an emberloop-rs change and you must verify, build a release, and update the running daemon.
metadata:
  origin: agent
---

# Ship an emberloop-rs change

Steps, in order. Read a step's reference before the step, not after.

1. Read the AGENTS.md chain for every crate you touch before editing.
2. Iterate mitts-first with focused tests (`mitts test -p <crate> ...`, never bare cargo: shared artifact cache, isolated target) or `scripts/check-changed` (`--base <ref>`, `--dry-run` for diff-aware Rust/Web/OpenAPI/icons/wire-diff/comments), then run full `scripts/check` with `background: true` and one wait. It must pass unchanged; never weaken it. Its `generated` stage needs the regenerated `openapi.json` and `schema.d.ts` staged, and staging is enough: ask before committing. Detail: `references/checks-and-tests.md`.
3. Build with `WICK_HOME=<data root> HOME=<real home> scripts/release`:
   - Default local build uses the fast `release-fast` profile (~13s warm version bump; only leaf crate `crates/wick` rebuilds) and skips `web/` when `target/web-build.sha` or `target/web-inputs.sha` is current (`--force-web` overrides).
   - For UI-only changes when the running daemon already supports sidecar `web/`, run `WICK_HOME=<data root> HOME=<real home> scripts/release --web-only` to build `web/` and atomically swap `<data root>/current/web` with zero Rust compile and no daemon restart (skip step 4 and go straight to step 5).
   - Use `--full` for an un-published `release` (`opt-level = 3`) build. Never add `--publish` unless asked, and say in the reply that it was not published. Detail: `references/release-and-install.md`.
4. For binary releases, queue the install with `target/release/wick --data-root <data root> update --file "$PWD/target/release/wick" --session <current session id>`. It only queues: the daemon restarts the Session once idle, so verify after that restart, not right after the command.
5. Prove the new release is live (`current` target, `--version`, `/api/version`, and for `web/` or `--web-only` a fingerprinted artifact plus a live page check): `references/release-and-install.md`.
6. For a behaviour change that reaches a live model, test it on a real Session: `references/live-session-testing.md`.

Delegation to a `worker` (tier, brief, one wait): `references/harness-and-sessions.md`.

## Where the detail lives

- `references/checks-and-tests.md`: focused test commands, `scripts/check` stages and budget, fmt and clippy, nextest timeouts and races, fixture contracts, proxy fault fixtures.
- `references/release-and-install.md`: version pinning on `--publish`, artifact checks, the queued install, and the live bundle, SSE and page proofs.
- `references/harness-and-sessions.md`: the worker brief, the update restart that deactivates reviewers, handle caching, ACP probing, tracing, token accounting, provider auth state.
- `references/repo-edits-and-commits.md`: hashline patch rules, checkpoint commits of a mixed checkout, a checkout shared with another agent, pushes, documenting committed behaviour, Mermaid renders, tmpfs builds, shell allowlists.
- `references/model-facing-text.md`: the five places tool behaviour reaches, subagent limits, proving prompt text from the binary, `el://docs` braces, reference-doc verification.
- `references/web-and-ci.md`: Svelte prop and schema fixture breaks, proxy event payloads, CI step order, the fallow gate pointer.
- The older references stay where they were: `baked-in-subsystems.md`, `dependency-upgrades.md`, `live-session-testing.md`, `new-harness-tool.md`, `pi-ai-pin.md`, `provider-auth-and-quota.md`, `proxy-failure-fixtures.md`, `shared-tree-commits.md`.
