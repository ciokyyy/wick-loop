---
type: note
---
# Audit consolidated (stages 1 to 4, one pass, batch audit-all)

Raw reports: `audit/raw/<stage>-<persona>.md`. Stage 5 not run (fixes since stage 1 are tracked in `resolution.md`). Raw ids: `1-zoom` (zoom-out), `1-cat` (inventive-catalyst), `2-comp`, `3-design`, `3-struct`, `3-style`, `4-ready`, `4-code` (codebase-details), `4-style`. Each number is the finding's order in its raw report.

## Blocker
- **B1 Parts table not closed** (unlisted parts, mixed inputs and outputs, unverified names, floating table): 2-comp-1, 3-struct-1, 3-struct-2, 3-struct-3.
- **B2 Resume predicate has a crash hole** (archive state machine can stall; restore over hot copies): 1-cat-1, 3-design-M3, 4-ready-crash, 4-ready-edges.
- **B3 Bundle-reader inventory incomplete** (proxy `History::open`, `splices.jsonl`, `launch.rs` workdir): 1-zoom-2, 3-design-M4(part).
- **B4 Four unrelated changes in one spec**: 1-zoom-1.
- **B5 Graph inventory pointer dangles** and Target file 14 has no per-file actions: 2-comp-2, 4-ready-B1, 4-style-8, 4-style-nit-editorial.
- **B6 New route breaks `scripts/check` OpenAPI diff gate**: 4-ready-B2, 4-code-1.
- **B7 Bash ticker seam unstated** (`Toolbox.config` private, GET helper, timeout): 4-code-2.
- **B8 Graph gate is blind** to bare `search_graph`, `tool.find.md` wording, baseline undated: 4-style-1, 4-code-10.
- **B9 `result` re-serves Delivered reports**: 1-cat-2.

## Major
- **M1 `result` pending predicate** (in-memory guard, stale guard after failed run, `submitted` set before drop, restart): 2-comp-6, 3-design-M5, 1-cat-5, 4-ready-pending, 4-code-5, 3-style-M1.
- **M2 4 MiB seen cap defeats D1** and eviction order undefined: 3-design-M1, 3-design-M2, 1-cat-4, 4-code-4, 1-zoom-8.
- **M3 Retry contract coupled to display cap**: 1-cat-3, 1-zoom-9, 3-design-N1.
- **M4 Bundle economics** (memory, duration, 512 MiB skip contract, legacy `seen/` leftover, disk, symlink ancestors): 3-design-M4, 3-design-N6, 4-ready-edges.
- **M5 D9 reversed unrecorded** and exclusion list mixes tool names: 3-design-M6, 3-style-M4, 4-code-12.
- **M6 `pending_count` duplicates `pending_len`**: 3-style-M2, 4-ready-nit, 4-style-1, 4-code-3, 3-design-N4.
- **M7 Glossary stale / contradicts bundle list**: 2-comp-11, 3-struct-4, 3-style-M3, 4-ready-glossary, 4-style-2, 4-code-11.
- **M8 `du` not implementable as scoped** (archived per-part bytes, home of the table, speculative tool, `--data-root` form, no tests): 2-comp-8, 4-ready-du, 4-code-6, 4-code-8, 1-zoom-5, 4-style-flag.
- **M9 Mechanism undefined for fresh reader** (tag, anchor, steer, states, session_url, "live"): 2-comp-3, 2-comp-7, 2-comp-10, 2-comp-4 (reply wording of the positional path), 2-comp-5 (`N.=$` edges), 2-comp-9 (trim predicate), 3-design-N2, 3-design-N3, 3-design-N5.
- **M10 Archive resume/restore ordering and phases absent**: 4-code-7, 4-ready-nit-phasing.
- **M11 Test plan below granularity** (`du`, `safe_rel_path`, resume, note_code_index, tool.edit.md pin): 4-code-8, 4-ready-nit.
- **M12 Risks omit security**, Alternatives lack D13 row, `SPILL1` vs tar fit: 3-struct-5, 3-struct-6, 1-zoom-4.
- **M13 D5 alternative: refuse `sleep` via `intercept.rs`**: 1-zoom-3.
- **M14 `direction`/`depth` ignored silently**: 1-zoom-6, 1-cat-7.
- **M15 Calibration/claims**: "about the size of events.zstd", 1.7 vs 1.8 GB, "at no cost", "second engine", "no per-reviewer spawn time" claim, `grep` records content, `exec/` is deleted not archived: 3-style-M5, 3-style-M6, 3-style-nits, 4-style-3, 4-style-4, 3-struct-12-nit.
- **M16 `positional_apply` unnamed, verification steps lack pass conditions, Reconcile unmarked**: 4-style-5, 4-style-6, 4-style-9, 4-style-10.
- **M17 Dead references after trim or bundle** (`spill/index.json` idea): 1-cat-6.
- **M18 Docs scope**: `docs/guide/mcp-servers.md` still says `project`; `note_code_index` home and sentence; brace glob: 4-ready-nit, 4-code-9, 4-style-nit.

## Nit
- N1 D4 text amendment and `active`/`pending` overlap: 3-style-M1, 1-zoom-7.
- N2 `seq` field vs per-path trim: 1-zoom-8.
- N3 Altitude (constants in design): 1-zoom-10.
- N4 Section numbering ambiguity, bare `decisions.md` link, Non-goal duplication: 3-struct-7, 3-struct-8.
- N5 Sleep classifier residual and adopt-to-background idea: 1-cat-8.
- N6 `graph` file count not reproducible: 3-design-N7.
- N7 Style nits listed in 3-style and 4-style.
