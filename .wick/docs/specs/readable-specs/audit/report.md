---
type: note
---
# Audit: readable-specs (Docs)

9 goldfish reports in `raw/`. Grouped, deduplicated, with proposed resolution.

## Blockers
1. `git check-ignore` lacks `--no-index`; tracked files never report. PROPOSE FIX: use `-v --no-index`, exit 1 = clean.
2. `local: true` toggle offered on repo Docs (`docs/**`, README...) but sync and hook cover only `.wick/docs/**`. PROPOSE FIX: tracking toggle only under `.wick/docs/`; repo Docs show no toggle (amend D20 wording, ADR 0090 note).
3. Spec tickets share `specs/<slug>/issues/attachments/`; per-file tracking cannot split it. PROPOSE FIX: per-ticket folders `issues/<NN>-<slug>/issue.md` + `attachments/` (same shape as loose Issues).
4. Target files miss `crates/api/src/lib.rs`, `web/src/lib/api/index.ts`, web tests (slots, SessionSplitPane, ProjectBar, SettingsMenu, IssueEditor, IssueStatusBadge), fixtures 001.md/005.md, `scripts/comment-budget.tsv`. PROPOSE FIX: add.

## Majors
- D-refs off by one (hook D27, check-ignore D28, exclude D26, rm --cached D23, built-ins D5). FIX.
- Trigger event named 4 ways; pick `startup_sync` on daemon start + `create_project`, plus save/toggle. FIX.
- No `### Verification plan`; invalid `cargo test -p api docs build openapi`; no phases. FIX: phases with per-phase gates.
- Frontmatter contract: lowercase keys only; tracked = no `local` key; `decisions` template uses live `## Problem / ## Facts`. FIX.
- `type: note` (build-log.md) undefined. FIX: add `note` type, no skeleton, listed in spec tree.
- `doc_create` granted to Scout. FIX: use `WRITERS`.
- Toolset tests pin counts (ALL 20, bridge 13, python signatures). FIX: list them and give doc_create returns/data_fields.
- One hook source: shell block from `project_docs`, frontmatter-only parse, dispatcher that chains a preserved user hook instead of append (fails open on `exit 0`). FIX.
- Exclude block last-writer-wins across worktrees: drop only entries whose path exists here and is not local; file lock. FIX.
- `spec` param unvalidated (path escape); attach `name` unvalidated. FIX.
- `ignore-fix` accepts any file/line: re-run check-ignore and require match; show blast radius. FIX.
- Tracking toggle lacks `baseVersion`; toggle back to tracked must `git add`. FIX.
- HEAD-tracked file switched local: warn next commit deletes it for everyone. FIX (warning text).
- `git mv .wick/issues` fails (untracked). FIX: `mv` + `git add`.
- Blocking `std::process` git in async handlers. FIX: reuse `session_files.rs:516` runner style.
- 9 statuses stay unmerged. ESCALATE (Q-A below).
- GLOSSARY `Issue` entry needs redefinition, not path swap. FIX.
- Counts: 90 ADRs, 60 `.scratch` entries. FIX.

## Questions for User
- Q-A: unify status set? a) read-time aliases to canonical `open | in-progress | blocked | done` + `resolution` field (rec) b) keep 9 values.
- Q-B: move ADRs into hidden `.wick/docs/adr/`? catalyst notes GitHub browsing cost. a) move (D15 stands, rec) b) keep `docs/adr/` as repo Docs.

## Nits
Label drift (Tracked/Local only; Apply fix), exclamation marks, hedged "if present" items, undefined grep-gate allowlist, altitude (function inventories). Fix in place.
