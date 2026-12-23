---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 01: Research: omp-ast as a hidden structural-search tool

- Status: research, not started
- Blocked by: user approval of the Research-first table below
- Spike home: `crates/spike` (not a workspace member of the product build)

## Problem

Can the `omp-ast` crate from the pinned `oh-my-pi` rev (9866fb8) give the model structural search, rewrite preview and outline without a heavy build or a second tree-sitter stack?

## What is known

- 9k lines. Modules: ops (`compile_pattern`, `apply_edits`, `resolve_language`), outline (`outline(source, lang)`), summary (`summarize_code`), parse_cache, 17 linked grammars.
- Default feature `wasm` pulls wasmtime and cmake: use `default-features = false`.
- Depends on local path crates `omp-xfs` and `omp-vfs`. The OMP workspace patches crates (grep-searcher, jaq-core) from `crates/vendor`; a git dependency may not receive those patches.
- Earlier `ast-grep-cli` run returned `[]` for one pattern: unverified, not a verdict.

## Research-first table (fill before any build)

| Question | Method | Result |
|---|---|---|
| Does it resolve and compile as a git dependency with `default-features = false`? | spike crate, `cargo check` | |
| Added compile time and binary size | `cargo build --release` before/after | |
| Do the patched vendor crates matter? | read workspace `[patch]`, try without | |
| Pattern quality on our Rust, TS and Svelte code | 10 real patterns from event logs | |
| Output size vs `grep` for the same task | replay | |
| Fits `edit` anchors (tagged views) | prototype `ast` result as path:line plus tag | |

## Shape if adopted

Hidden tool (`Advertise::Never`, like `build`), reachable as `tools.ast(...)` inside `execute`: pattern + lang + path to matches, rewrite as a preview diff applied through `edit`, outline mode. Needs: tool prompt, schema, contract test, `crates/tools/AGENTS.md` bullet, docs/guide page.

## Notes

Out of scope:

`omp-vcs` (heavy gitoxide + jj-lib, the model already uses git through bash), `omp-edit`, `omp-xfs`.

## Acceptance

The table is filled, the user has approved or rejected adoption, and the result is recorded here.
