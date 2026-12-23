# Docs

- Status: Approved
- Decisions: ./decisions.md

## Overview

Unify all Project Markdown documents—specs (`decisions.md`, `design.md`, build Issues), loose Issues, Architecture Decision Records (ADRs), and repository guides/instruction files—under one **Docs** domain and right-panel editor. Every document stays readable Markdown with fenced `openui` component blocks rendered as rich HTML in the UI, typed scaffolding via a `doc_create` tool backed by five built-in templates, and per-file git tracking synced to `.git/info/exclude` with `git check-ignore` diagnostics and a pre-commit guard. `.scratch/` and `.wick/issues/` are retired into `.wick/docs/`.

## The problem

1. Specs, decisions, designs, build tickets, user Issues, ADRs, and guides are fragmented across `.scratch/` (git-ignored), `.wick/issues/` (git-ignored), `docs/adr/`, and `docs/guide/`, with separate tools and workflows (`crates/api/src/issues.rs`, `crates/api/src/build.rs`, `.scratch/<slug>/`).
2. User Issues and `ember-slice` build tickets use two incompatible folder shapes, two status vocabularies (`open | waiting-approval | accepted | fixed` vs `todo | in-progress | in-review | done | parked`), and two workflows even though both represent work items with status, attachments, fix reports, and approval.
3. `.scratch/` is wholly git-ignored, preventing specs, decisions, and designs from surviving clones while offering no per-file toggle between committed specs and sensitive local notes.
4. `.wick/.gitignore` ignores `issues/` globally, silently hiding tracked spec tickets unless checked with `git check-ignore`.
5. Only loose Issues under `.wick/issues/` have a rich TipTap + OpenUI editor (`web/src/lib/components/IssueEditor.svelte`); specs, ADRs, and guides are edited as raw text without template structure or component validation.

## Goals

- Store Wick-managed Docs under `.wick/docs/`: `specs/<slug>/` (`decisions.md`, `design.md`, `issues/<NN>-<slug>/issue.md` + `attachments/`, optional `build-log.md`), `issues/<NNN>-<slug>/issue.md` + `attachments/` for loose Issues, and `adr/NNNN-<slug>.md` for ADRs.
- Show and edit repository Docs (`docs/**`, `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`) in place in the Docs panel without moving them.
- Unify Issues and build tickets into one entity with canonical statuses (`open | in-progress | blocked | done`) and optional `resolution` (`fixed | accepted | parked`), preserving attachments, fix reports, approval, and loose-to-spec promotion.
- Ship five built-in Wick templates (`decisions`, `design`, `issue`, `adr`, `guide`) enforced at scaffold (`doc_create` tool) and validated in the editor.
- Provide per-file git tracking (`local: true` in frontmatter, omitted when tracked) restricted to `.wick/docs/**`, synced to a `# >>> wick-docs-local` block in `.git/info/exclude` (worktree-shared), guarded by `git check-ignore -v --no-index` warnings, user-confirmed `ignore-fix`, and a `.githooks/pre-commit` hook.
- Replace the right-panel `Issues` tab with `Docs`, extending the TipTap + OpenUI editor across all Doc types.
- Migrate all 90 ADRs (`docs/adr/` -> `.wick/docs/adr/`), active `.scratch/` folders (after User confirms the delete list), `.wick/issues/`, `.wick/.gitignore`, and all skill/agent instructions referencing retired paths.

## Non-goals

- Project-defined custom templates (`decisions.md` D5 restricts v1 to the five built-in Wick templates; Project templates defer to a follow-up).
- Allowing `local: true` or a UI tracking toggle on repository Docs outside `.wick/docs/**` (`docs/**`, `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`).
- Rewriting git history (`filter-repo` / `BFG`) when toggling a previously committed Doc to `local: true` (Wick runs `git rm --cached` and warns that history retains older commits).
- Modifying `wick://docs/<topic>` in `crates/tools/src/docs.rs` (internal runtime MCP/config help stays separate from Project Docs).
- Automatic deletion of retired `.scratch/` folders without explicit User sign-off on the deletion list.

## Resolutions

- **Q-A (Unified status vocabulary):** Canonical `status` is `open | in-progress | blocked | done` with optional `resolution` (`fixed | accepted | parked`); `open` is default when omitted; read-time aliases map legacy `todo` -> `open`, `in-review` / `waiting-approval` -> `in-progress`, `fixed` / `accepted` / `done` -> `done` (preserving `resolution` on `fixed`/`accepted`), and `parked` -> `blocked` (`resolution: parked`) (User accepted Q-A = `a`; audit report).
- **Q-B (ADR directory migration):** Move all 90 existing ADRs from `docs/adr/` to `.wick/docs/adr/` in one `git mv` pass with all internal, code-comment, site, and skill links rewritten (User accepted Q-B = `a`, matching D15).
- **Q1 (Spec ticket folder layout):** Use per-ticket folders `.wick/docs/specs/<slug>/issues/<NN>-<slug>/issue.md` + `attachments/` so per-file `local: true` tracking never leaks or hides sibling attachments (audit blocker #3 + Q1).
- **Q2 (Docs route & API shape):** Replace `/api/projects/{id}/issues*` with `/api/projects/{id}/docs*` (`GET/POST /docs`, `GET/PUT /docs/item`, `POST /docs/move`, `POST /docs/tracking`, `POST /docs/ignore-fix`, `POST /docs/attachments`) and regenerate `openapi.json` + `schema.d.ts` atomically in the cutover phase (User accepted Q2 recommendation).
- **Q3 (Template validation & strictness):** Soft validation warnings in `DocEditor` for missing skeleton headings and disallowed `openui` component types per template, without blocking save (User accepted Q3 recommendation).
- **Q4 (`doc_create` tool surface & role gate):** Add `doc_create` as `Surface::Bridge` gated to `WRITERS` (`Elephant | Reviewer | Worker`, excluding `Scout` and `Goldfish`) (User accepted Q4 recommendation; audit role-gate fix).
- **Q5 (Repository Docs tracking restriction):** Restrict `local: true` and the tracking toggle strictly to `.wick/docs/**`; repository Docs outside `.wick/docs/**` render as `Tracked` with no toggle, amending D20 wording and ADR 0090's note (audit blocker #2 + Q5).
- **Q6 (Pre-commit hook chaining):** Ship `.githooks/pre-commit` and install a single managed shell block via `project_docs` that checks only leading `---` frontmatter of staged `.wick/docs/**` files and chains any preserved user `.git/hooks/pre-commit` instead of appending after `exit 0` (audit major + Q6).

## Open questions

None.

## Critical user journeys

1. **Create and edit a Doc from the Docs panel:** User opens the `Docs` tab in the right panel (`session.rightPanel`), clicks `+ New`, picks a template (`decisions`, `design`, `issue`, `adr`, `guide`) and optional spec slug, optionally toggles `Local only`, and edits sections and `openui` blocks inside `DocEditor` (TipTap) or Source mode; `baseVersion` conflict detection offers reload or overwrite.
2. **File a loose Issue, attach screenshots, and promote to a spec:** User creates a loose Issue under `.wick/docs/issues/011-<slug>/issue.md`, pastes/drops PNG/JPEG/WebP/GIF images into `attachments/`, reviews `CodeDiff`/`Board` OpenUI previews, clicks `Accept` (`status: done`, `resolution: accepted`) or `Fix` (inserts fix prompt into composer), or moves the loose Issue folder into `.wick/docs/specs/<slug>/issues/<NN>-<slug>/` via `Move to spec`.
3. **Toggle per-file git tracking safely:** On a `.wick/docs/**` Doc, user switches `Tracked` <-> `Local only`. Switching to `Local only` writes `local: true`, syncs `.git/info/exclude`, and runs `git rm --cached`; if `git cat-file -e HEAD:<path>` exists, a warning explains history still holds prior commits and the next commit deletes the file for collaborators. Switching back to `Tracked` removes `local`, updates `.git/info/exclude`, and runs `git add` if unignored.
4. **Surface and resolve `.gitignore` conflicts:** On scaffold (`doc_create`), save, or `startup_sync`, Wick runs `git check-ignore -v --no-index -z` on tracked Docs. If an ignore rule matches (e.g. `.wick/.gitignore:2`), `doc_create` includes the matching `file:line` rule in its tool warning and the editor shows the offending rule, affected blast radius, and a one-click `Apply fix` button (`POST /docs/ignore-fix`) that only edits the ignore file after explicit User confirmation.
5. **Agent scaffolds Docs and links a build:** An Elephant, Worker, or Reviewer calls `tools.doc_create(...)` inside `execute` to scaffold a spec `decisions.md`, `design.md`, `issue`, `adr`, or `guide` from its built-in template; `ember-build` links the Session to `.wick/docs/specs/<spec>/issues` via `POST /api/sessions/{id}/build`, reading ticket status/aliases, `blocked_by`, `## Parked`, and `build-log.md`.

## Technical plan

```mermaid
flowchart LR
  UI["DocsPanel + DocEditor (web)"] -->|typed client| API["crates/api/src/docs.rs + build.rs"]
  Tools["doc_create + build (crates/tools)"] -->|HTTP / fs| API
  Tools -->|fs + git| Core["crates/api/src/project_docs.rs"]
  API --> Core
  Daemon["crates/daemon startup_sync"] --> Core
  Core --> Disk[".wick/docs/** + repo Docs"]
  Core --> Exclude[".git/info/exclude (# >>> wick-docs-local)"]
  Core --> Hook[".githooks/pre-commit & .git/hooks/pre-commit"]
```

### 1. Storage layout, path scoping, and `is_tracking_managed`

- **Managed Docs root (`.wick/docs/`):**
  - `specs/<slug>/decisions.md`
  - `specs/<slug>/design.md`
  - `specs/<slug>/build-log.md` (plain note `type: note`, listed in spec tree without template skeleton validation)
  - `specs/<slug>/issues/<NN>-<slug>/issue.md` + `attachments/` (per-ticket folder so `local: true` on one ticket never affects sibling attachments)
  - `issues/<NNN>-<slug>/issue.md` + `attachments/` (loose Issues)
  - `adr/NNNN-<slug>.md`
- **Repository Docs (edited in place, never moved):** `docs/**/*.md`, `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`.
- **Single path predicate:** `project_docs::is_tracking_managed(rel)` returns `true` iff `rel` is normalized under `.wick/docs/` (with symlink/traversal resolution confined to canonical Project root). Both API (`POST /docs/tracking`, `PUT /docs/item`), `doc_create`, `.git/info/exclude` sync, `.githooks/pre-commit`, and the Docs UI share this rule—repository Docs never accept `local: true` and render `Tracked` without a toggle.
- **Path validation:** `spec` slugs match `^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$`; attachment filenames use `attachments::sanitize` + `write_unique`; any path containing `..` or resolving outside canonical Project root is rejected with `400`.

### 2. Unified Issue model, frontmatter contract, and status normalization

- **Lowercase frontmatter keys only:** `title`, `status`, `local`, `blocked_by`, `starting_point`, `review`, `check`, `commit`, `docs`, `type`, `resolution`. Unknown frontmatter keys are preserved round-trip on save.
- **Tracking key rule:** `local: true` is written only when local; tracked files omit the `local` key entirely.
- **Canonical statuses (`open | in-progress | blocked | done`):**
  - Default when `status` is absent: `open`.
  - Optional `resolution`: `fixed | accepted | parked`.
  - Read-time alias table shared by `project_docs` (Rust) and `web/src/lib/docs.ts` (TypeScript):
    - `todo` -> `status: open`
    - `in-review`, `waiting-approval` -> `status: in-progress`
    - `fixed` -> `status: done`, `resolution: fixed`
    - `accepted` -> `status: done`, `resolution: accepted`
    - `parked` -> `status: blocked`, `resolution: parked`
  - Writing from the UI emits canonical `status` + `resolution` (`Accept` sets `status: done`, `resolution: accepted`; `Fix` handoff leaves status unchanged until resolved). `build.rs` and `vendor/ember/ember-build/scripts/tickets` accept both canonical and alias statuses while reporting normalized progress.

### 3. Five built-in templates and `doc_create` tool

- **Built-in templates (v1 only; Project templates deferred):**
  - `decisions`: `# <Title>` + `## Problem`, `## Facts`, `## Decisions`, `## Open questions`; allowed components: `Callout`, `DataTable`, `MetricGrid`, `ActionBar`.
  - `design`: `# <Title>`, `- Status: Draft`, `- Decisions: ./decisions.md` + `## Overview`, `## The problem`, `## Goals`, `## Non-goals`, `## Open questions`, `## Critical user journeys`, `## Technical plan`, `## Alternatives considered`, `## Risks & Limits`, `## Detailed implementation plan`; allowed components: `Callout`, `DataTable`, `MetricGrid`, `BarChart`, `ActionBar`.
  - `issue`: frontmatter (`status: open`, optional `blocked_by`, `starting_point`, `review`, `check`, `commit`, `docs`) + `# <Title>` + `## Problem`, `## Acceptance`, `## Notes`; allowed components: `CodeDiff`, `Board`, `Callout`, `DataTable`, `MetricGrid`.
  - `adr`: `# <Title>` + context/decision/consequences skeleton; allowed components: `Callout`, `DataTable`.
  - `guide`: frontmatter (`title`, `description`) + `# <Title>` + `## Overview`, `## Usage`, `## Example`; allowed components: `Callout`, `DataTable`, `MetricGrid`, `ActionBar`.
- **`doc_create` bridge tool (`crates/core/src/toolset.rs`, `crates/tools/src/doc_create.rs`):**
  - Registered in `toolset::ALL` (`ALL: [Entry; 21]`, `bridge().count() == 14`) with `Surface::Bridge` and `roles: WRITERS` (`Elephant | Reviewer | Worker`; denied for `Scout` and `Goldfish` in `contract.rs`).
  - Python signature: `doc_create(template, slug, title=None, spec=None, local=False)` returning `DocCreateResult` with `data_fields: &["path", "tag", "template", "local", "warnings"]`.
  - Resolves destination under `.wick/docs/` (refuses overwrite if file exists), seeds frontmatter + template skeleton, records snapshot in `toolbox.seen()` for subsequent `edit`, syncs `.git/info/exclude` when `local=True`, runs `git check-ignore -v --no-index -z` when `local=False`, and appends any `<ignore_file>:<line> <pattern>` hit to `warnings` and tool text.

### 4. Per-file git tracking, `.git/info/exclude`, `git check-ignore`, and pre-commit hook

- **Async git runner (`crates/api/src/project_docs.rs`):** Matches `crates/api/src/session_files.rs` (`tokio::process::Command`, `GIT_TIMEOUT`, `GIT_TERMINAL_PROMPT=0`, `-c core.quotepath=false`, `kill_on_drop(true)`).
- **Worktree-safe `.git/info/exclude` sync:**
  - Resolves shared exclude path via `git rev-parse --git-path info/exclude`.
  - Serializes writes with an advisory file lock (`<git-common-dir>/wick-docs-exclude.lock`).
  - Parses the managed `# >>> wick-docs-local` ... `# <<< wick-docs-local` block, merges existing entries with the current worktree scan:
    - Any `.wick/docs/**` file present in this worktree with `local: true` adds `<rel>` (and `<ticket-dir>/` for `issue.md` bundles so its `attachments/` stay local too).
    - Any managed entry whose path exists in this worktree *without* `local: true` is removed.
    - Entries for paths absent on the current branch/worktree are preserved unless explicitly toggled/deleted in this worktree, preventing one worktree from stripping another branch's local notes.
- **`startup_sync`:** Invoked on daemon startup (`crates/daemon/src/lib.rs`) for loaded projects and on `create_project` / `clone_project` (`crates/api/src/routes.rs`). Fast-skips projects that have neither `.wick/docs/` nor an existing `# >>> wick-docs-local` block so unrelated repos incur zero git subprocesses.
- **Toggle endpoint (`POST /api/projects/{id}/docs/tracking`):**
  - Requires `baseVersion`; returns `409` on mismatch unless `force: true`.
  - Rejects non-`.wick/docs/**` paths with `400`.
  - `Tracked -> Local only`: updates frontmatter (`local: true`), syncs `.git/info/exclude`, runs `git rm --cached -- <path>` (ignoring "did not match any files"), checks `git cat-file -e HEAD:<path>` to include a `"next commit deletes this Doc for everyone; git history retains earlier versions"` warning when true.
  - `Local only -> Tracked`: removes `local` from frontmatter, syncs `.git/info/exclude`, runs `git check-ignore -v --no-index -z -- <path>`, and runs `git add -- <path>` if not ignored.
- **`git check-ignore` and `ignore-fix`:**
  - Checks all tracked `.wick/docs/**` files via batched `git check-ignore -v --no-index -z --stdin` (exit `1` = clean, exit `0` = parse NUL records `source \0 line \0 pattern \0 path \0`, >1 = real git error).
  - `POST /api/projects/{id}/docs/ignore-fix` accepts `{ path, source, line, edit }`, re-verifies `git check-ignore -v --no-index -z` matches `{source, line}`, computes affected tracked files (blast radius), previews the diff, and writes the user-confirmed edit to `source` using `baseVersion` / atomic write. Never auto-edits ignore files without confirmation.
- **Pre-commit hook (`.githooks/pre-commit` + installer in `project_docs`):**
  - Single managed shell block (`# >>> wick-docs-pre-commit` ... `# <<< wick-docs-pre-commit`) installed into `git rev-parse --git-path hooks/pre-commit` when missing, preserving any pre-existing user hook by moving/renaming or invoking it cleanly before/after rather than appending after a user `exit 0`.
  - Loops over `git diff --cached --name-only --diff-filter=ACM -z`, filters `.wick/docs/*.md` / `.wick/docs/**/*.md`, reads staged blob via `git show :<path>`, inspects *only* the leading `---` YAML frontmatter block for `local: true` (never matches body prose), and exits non-zero listing offending paths.

### 5. Docs UI (`DocsPanel`, `DocEditor`, `DocStatusBadge`, OpenUI)

- **Plugin slot & layout wiring:** `web/src/lib/plugins/builtins.ts` renames the `session.rightPanel` item `{ id: 'docs', title: 'Docs', icon: 'file-text', component: DocsPanel, mobile: 'tab', order: 200 }`. `SessionSplitPane.svelte`, `+layout.svelte`, `ProjectBar.svelte`, `SettingsMenu.svelte`, and `SessionHub.svelte` rename `issues` slot references to `docs`.
- **Navigation & creation:** `DocsPanel.svelte` groups files into `Specs` (per-spec tree: `decisions.md`, `design.md`, `build-log.md`, `issues/`), `Issues` (loose Issues), `ADRs`, and `Repo Docs` (`docs/**`, `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`). Supports creating from the five templates, moving loose Issues into a spec (`Move to spec`), and displaying tracking state (`Tracked` / `Local only` toggle on `.wick/docs/**`; read-only `Tracked` pill on repo Docs) plus inline `ignore-fix` confirmation banner (`Apply fix`).
- **Editor & status badge:** `DocEditor.svelte` extends TipTap `IssueEditor` to all Doc types with soft template checks (missing required section headings, disallowed `openui` node names). `DocStatusBadge.svelte` renders canonical status (`open | in-progress | blocked | done`) and optional `resolution` (`fixed | accepted | parked`) badges while normalizing legacy aliases via `web/src/lib/docs.ts`.

### 6. Untangle check

- **Hidden links removed:** Shared `project_docs` module becomes the single source of truth for `is_tracking_managed(rel)`, status alias normalization, frontmatter parsing, and `.git/info/exclude` locking so `docs.rs`, `build.rs`, `doc_create.rs`, `daemon`, and `.githooks/pre-commit` do not drift.
- **Needless links removed:** Eliminated dual Issue vs ticket folder schemas (`issues/<NN>-<slug>.md` vs `issues/<NNN>-<slug>/issue.md`) by standardizing spec tickets on `<NN>-<slug>/issue.md` + `attachments/`, reusing `attachments.rs` and `previewText` without special-casing shared attachments.
- **Surplus/special cases removed:** Repository Docs (`docs/**`, root `.md` files) edit through the same `GET/PUT /docs/item` endpoint and `DocEditor`, gated solely by `is_tracking_managed(rel) == false` instead of a parallel repository-file API.
- **Internal prefactor:** Extract `crates/api/src/project_docs.rs` and `web/src/lib/docs.ts` *before* wiring UI/tool surfaces, and update `crates/api/src/build.rs` in lockstep with ticket folder shape changes.

## Alternatives considered

- **Keep `.scratch/` and `.wick/issues/` separate:** Rejected because it duplicates editor/API code, keeps specs excluded from git by default, and splits build tickets from user Issues.
- **Suffix local files as `*.local.md` instead of frontmatter + `.git/info/exclude`:** Rejected because toggling tracking would rename files and break markdown links and OpenUI references.
- **Auto-rewrite `.gitignore` on ignore conflict:** Rejected because `!` negation fails when a parent directory is ignored and automated ignore edits can silently expose or hide unrelated files; user confirmation with `file:line` blast radius is safer.
- **Project-defined templates in v1:** Rejected per D5 to ship deterministic five-template scaffolding and component rules first.

## Risks & Limits

- **Parallel spec overlaps (coordinate before merging):**
  - `grill-compact` (D4): Touches `Grill.svelte`, `IssuesPanel.svelte` (`DocsPanel.svelte`), and `appendGrillAnswers` in `web/src/lib/issues.ts` (`web/src/lib/docs.ts`). `grill-compact` keeps full question+answer format in Docs/Issues while compacting Session Grill; keep `appendGrillAnswers` contract intact across the `issues.ts` -> `docs.ts` rename.
  - `ui-motion`: Touches `SessionSplitPane.svelte` and `Sidebar.svelte`. Keep slot-id rename `'issues'` -> `'docs'` in `SessionSplitPane.svelte` isolated from animation/transition classes.
  - `session-bugs` (B3): Mentions voice input in `IssuesPanel.svelte:65-83`. Preserve voice composer bindings when renaming/extending `IssuesPanel.svelte` -> `DocsPanel.svelte`.
  - `arch-review` (A3, A5, W3–W4): Touches `crates/prompts/src/lib.rs`, `crates/tools/src/execute.rs`, `crates/daemon/src/lib.rs`, `crates/api/src/routes.rs` (Project lifecycle), and web nav/feed. Add `doc_create` via `toolset.rs` + `prompts::defaults` following A3's resolver, and call `startup_sync` cleanly at `create_project`/`clone_project`/daemon startup.
  - `notifications`, `plugin-sessions` (Apps), `browser-routing`: No file conflicts with Docs endpoints; `plugin-sessions` adds `Apps` left-sidebar items while Docs owns `session.rightPanel` `docs` tab.
- **Pre-commit hook vs `core.hooksPath`:** If a repo sets custom `core.hooksPath`, Wick writes/checks `git rev-parse --git-path hooks/pre-commit`, and also ships `.githooks/pre-commit` for repo-wide hook setups.
- **Git history retention:** Switching a previously committed Doc to `local: true` removes it from the index (`git rm --cached`) with an explicit warning; older commits remain in history until the repository chooses to rewrite history manually.
- **Comment budget gate (`scripts/check-comments`):** Every newly added `.rs`, `.svelte`, or `.ts` file defaults to `0` whole-line `//` comments unless listed in `scripts/comment-budget.tsv`.
- **`.scratch/` cleanup safety:** Retired `.scratch/` directories are never removed until the User reviews and confirms the explicit deletion list (active parallel specs in `.scratch/{plugin-sessions,arch-review,session-bugs,grill-compact,notifications,browser-routing,ui-motion,build-all,readable-specs}` migrate or complete first).

## Detailed implementation plan

### Rollout phases & verification gates

1. **Phase 1 — Prefactor & Core Domain (`project_docs`, `build`, `toolset`, `prompts`, `doc_create`):**
   - Create `crates/api/src/project_docs.rs` and `.githooks/pre-commit`; extend `crates/core/src/toolset.rs`, `crates/prompts`, and `crates/tools/src/doc_create.rs`; update `crates/api/src/build.rs`.
   - Gate: `cargo test -p wick-core`, `cargo test -p prompts`, `cargo test -p tools`, `cargo test -p api build`.
2. **Phase 2 — Docs API, Startup Sync & OpenAPI Cutover:**
   - Replace `crates/api/src/issues.rs` with `crates/api/src/docs.rs`; wire `/api/projects/{id}/docs*` in `crates/api/src/routes.rs` and `startup_sync` in `crates/daemon/src/lib.rs`; regenerate `openapi.json` and `web/src/lib/api/schema.d.ts`.
   - Gate: `cargo test -p api`, `cargo test -p daemon`, `cargo run -p api --bin dump_openapi`, `bun --cwd web run generate:api`, `scripts/check-comments`.
3. **Phase 3 — Web Docs UI & Tests:**
   - Replace `web/src/lib/issues.ts` with `web/src/lib/docs.ts`; rename/extend `IssuesPanel` -> `DocsPanel`, `IssueEditor` -> `DocEditor`, `IssueStatusBadge` -> `DocStatusBadge`; update `builtins.ts`, `+layout.svelte`, `SessionSplitPane.svelte`, `ProjectBar.svelte`, `SettingsMenu.svelte`, `SessionHub.svelte`, `SpecView.svelte`, `api/index.ts`, OpenUI fixtures, and all web tests.
   - Gate: `bun --cwd web run check`, `bun --cwd web test`, `bun --cwd web run build`, `browser-python` screenshots at `1280x800` and `390x844`.
4. **Phase 4 — Docs, ADR, Guide, Skill & `.scratch` Migration:**
   - `git mv` 90 ADRs from `docs/adr/` -> `.wick/docs/adr/` with internal links and ADR 0090 amended; migrate `.wick/issues/` -> `.wick/docs/issues/`; remove `issues/` from `.wick/.gitignore`; update `docs/guide/`, `AGENTS.md`, `GLOSSARY.md`, `CLAUDE.md`, `site/src/components/SiteFooter.astro`, `.wick/editor/pages/`, `vendor/ember/`, `.agents/skills/`, and `scripts/install-ember`; migrate active `.scratch/` folders to `.wick/docs/specs/` and present `.scratch/` delete list for User confirmation.
   - Gate: `scripts/check` + zero unallowlisted hits in `git grep --untracked` gate.

### Target files

#### 1. `crates/api/src/project_docs.rs` (Create)
- Scope: Core Docs path/frontmatter/status/git-tracking domain shared by API, daemon startup, and build/tool checks.
- Changes: Implement `is_tracking_managed(rel)`, path/spec slug validation, lowercase frontmatter parser/serializer (omitting `local` when tracked), canonical status + alias normalization (`open | in-progress | blocked | done` + `resolution`), async git runner (`tokio::process`, `GIT_TIMEOUT`, `GIT_TERMINAL_PROMPT=0`, `-c core.quotepath=false`, `kill_on_drop`), worktree-safe `.git/info/exclude` `# >>> wick-docs-local` sync with advisory file lock, batched `git check-ignore -v --no-index -z --stdin`, `ignore-fix` validator, `startup_sync` (guarded on `.wick/docs/` or existing exclude marker), and pre-commit hook installer chaining preserved user hooks.

#### 2. `.githooks/pre-commit` (Create)
- Scope: Shipped repo pre-commit hook matching `project_docs` hook block.
- Changes: Inspect staged `.wick/docs/**/*.md` blobs (`git diff --cached --name-only --diff-filter=ACM -z`, `git show :<path>`), parse only leading `---` YAML frontmatter block for `local: true`, and exit non-zero listing blocked paths.

#### 3. `crates/api/src/docs.rs` (Create) and `crates/api/src/issues.rs` (Delete)
- Scope: HTTP API handlers for Docs listing, read/write, move-to-spec, tracking toggle, ignore-fix, and image attachments.
- Changes: Replace `issues.rs` with `docs.rs` exposing `list_docs`, `create_doc` (from template or loose issue), `get_doc`, `put_doc` (`baseVersion` + `409` + `git check-ignore` warnings), `move_doc` (loose issue -> spec issue), `set_doc_tracking` (`baseVersion`, `git rm --cached` / `git add`, HEAD warning via `git cat-file -e HEAD:<path>`, `exclude` sync), `apply_ignore_fix` (re-verifies `git check-ignore -v --no-index -z`, reports blast radius, requires matching `file:line`), and `attach_doc_image` (per-ticket `attachments/`).

#### 4. `crates/api/src/lib.rs` (Modify)
- Scope: API crate module exports.
- Changes: Replace `pub mod issues;` with `pub mod docs;` and `pub mod project_docs;`.

#### 5. `crates/api/src/attachments.rs` (Modify)
- Scope: Attachment helpers and `.wick/.gitignore` handling.
- Changes: Stop calling `attachments::ignore(root, "issues/")` on issue creation (keep `files/` gitignore behavior intact; per-ticket `attachments/` follow ticket tracking via `project_docs`).

#### 6. `crates/api/src/build.rs` (Modify)
- Scope: Build-session spec linking and ticket parsing.
- Changes: Resolve `<Project root>/.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md` (with `spec` validated), parse canonical + alias statuses via `project_docs`, include optional `resolution`, and expose `build-log.md` (`type: note`) without failing on non-ticket files.

#### 7. `crates/api/src/routes.rs` (Modify)
- Scope: Axum router, OpenAPI `ApiDoc`, and Project creation/clone hooks.
- Changes: Replace `/api/projects/{id}/issues*` routes with `/api/projects/{id}/docs*` routes and `ApiDoc` paths/schemas; invoke `project_docs::startup_sync` in `create_project` and `clone_project`.

#### 8. `crates/api/src/files.rs`, `crates/api/src/design.rs`, `crates/api/src/sse.rs` (Modify)
- Scope: Path/ADR comments and file-serving compatibility.
- Changes: Update ADR path comments (`docs/adr/` -> `.wick/docs/adr/`) in `design.rs:93`, `files.rs:96`, `sse.rs:53`, and verify `files.rs` serves `.wick/docs/` attachment paths under existing Project-root sandbox rules.

#### 9. `crates/daemon/src/lib.rs` (Modify)
- Scope: Daemon boot initialization.
- Changes: Run `project_docs::startup_sync` across loaded projects during daemon startup so `.git/info/exclude`, pre-commit hook, and ignore warnings stay current across restarts.

#### 10. `crates/api/tests/docs.rs` (Create), `crates/api/tests/issues.rs` (Delete), `crates/api/tests/build.rs`, `crates/api/tests/fixtures/build/04-four.md`, `crates/api/tests/plugins.rs` (Modify)
- Scope: API integration and contract test suites.
- Changes: Replace `issues.rs` integration tests with `docs.rs` covering templates, repo Docs editing (no tracking toggle), per-ticket attachments, `move_doc`, `set_doc_tracking` (`git rm --cached`, `409`, HEAD warning), `git check-ignore -v --no-index`, `ignore-fix`, worktree-safe `exclude` sync, and pre-commit hook chaining; update `build.rs`, `04-four.md`, and `plugins.rs:186` from `.scratch/` to `.wick/docs/specs/`.

#### 11. `crates/core/src/toolset.rs` (Modify)
- Scope: Central tool catalogue (`ALL`) and role gates.
- Changes: Add `doc_create` (`Surface::Bridge`, `WRITERS`, `doc_create(template, slug, title=None, spec=None, local=False)`, `returns: "DocCreateResult"`, `data_fields: &["path", "tag", "template", "local", "warnings"]`); update `ALL: [Entry; 21]`, `bridge().count() == 14`, and `python_signatures_and_returns_match_the_catalogue_table`.

#### 12. `crates/prompts/src/lib.rs`, `crates/prompts/src/defaults.rs`, `crates/prompts/prompts/tool.doc_create.description.md` (Create), `crates/prompts/prompts/policy.md`, `crates/prompts/prompts/openui.md`, `crates/prompts/src/tests.rs` (Modify)
- Scope: Embedded prompt catalogue and identifier contract tests.
- Changes: Add `TOOL_DOC_CREATE` (`tool.doc_create.description`), register `doc_create` + parameter names (`template`, `slug`, `title`, `spec`, `local`) in `tests.rs` allowlists, and update `policy.md`/`openui.md` Docs & template guidance.

#### 13. `crates/tools/src/doc_create.rs` (Create), `crates/tools/src/lib.rs`, `crates/tools/src/execute.rs`, `crates/tools/src/read.rs`, `crates/tools/src/build.rs`, `crates/tools/tests/contract.rs`, `crates/tools/tests/hidden_build.rs` (Modify)
- Scope: `doc_create` runtime implementation, Python execute bridge wrapper, and tool tests.
- Changes: Implement `doc_create::run` (validate template/slug/spec, create `.wick/docs/` file from built-in template, record in `toolbox.seen()`, sync `exclude` if `local`, run `git check-ignore -v --no-index -z` if tracked and warn with `file:line`), wire in `lib.rs`, update `execute.rs:3989` `python_wrappers_expose_every_bridge_data_field` (`fields-ok 14`), update `read.rs:193` ADR comment, `build.rs` spec path text, `contract.rs` role tests (`Scout` denied), and `hidden_build.rs` fixtures.

#### 14. `crates/harness-acp/src/lib.rs`, `crates/harness-agy/src/lib.rs`, `crates/harness-pi/src/catalogue.rs` (Modify)
- Scope: ADR reference comments.
- Changes: Update `docs/adr/0080-...` comments to `.wick/docs/adr/0080-...`.

#### 15. `openapi.json` and `web/src/lib/api/schema.d.ts` (Modify, Generated)
- Scope: Regenerated OpenAPI schema and TypeScript types.
- Changes: Regenerate via `cargo run -p api --bin dump_openapi` and `bun --cwd web run generate:api` after Docs/Build DTO updates.

#### 16. `scripts/comment-budget.tsv` and `scripts/check-comments` (Modify)
- Scope: Comment-budget CI gate and ADR hint message.
- Changes: Add explicit budgets for any new/renamed `.rs`/`.svelte`/`.ts` files (or keep `0`), rename `issues` entries if needed, and update `scripts/check-comments:72` ADR path from `docs/adr` to `.wick/docs/adr`.

#### 17. `web/src/lib/api/index.ts` (Modify)
- Scope: Typed daemon API client.
- Changes: Replace `issues`/`issue`/`createIssue`/`updateIssue`/`attachIssueImage` with `docs`, `doc`, `createDoc`, `updateDoc`, `moveDoc`, `setDocTracking`, `applyIgnoreFix`, and `attachDocImage`.

#### 18. `web/src/lib/docs.ts` (Create), `web/src/lib/issues.ts` (Delete), `web/src/lib/docs.test.ts` (Create), `web/src/lib/issues.test.ts` (Delete)
- Scope: Docs client-side domain helpers and tests.
- Changes: Move `splitFront`/`joinFront`, `previewText`, `fixText`, `acceptDocText`, `appendGrillAnswers` (preserving `grill-compact` D4 compatibility), `wickslateEmbedUrl`, and canonical `statusTone`/`normalizeStatus` (`open | in-progress | blocked | done` + optional `resolution` + legacy aliases) into `docs.ts` with updated unit tests.

#### 19. `web/src/lib/plugins/builtins.ts`, `web/src/routes/+layout.svelte`, `web/src/lib/components/{SessionSplitPane,ProjectBar,SettingsMenu,SessionHub,SpecView}.svelte` (Modify)
- Scope: Built-in right-panel registration and shell/navigation wiring.
- Changes: Rename `session.rightPanel` entry `'issues'` -> `'docs'` (`title: 'Docs'`, `component: DocsPanel`, `mobile: 'tab'`); update `+layout.svelte` (`docsPanelId`, `ondocs`, `docsDisabledReason`), `SessionSplitPane.svelte:434`, `ProjectBar.svelte`, `SettingsMenu.svelte`, `SessionHub.svelte`, and `SpecView.svelte` (per-ticket path + `build-log.md` note support).

#### 20. `web/src/lib/components/DocsPanel.svelte` (Create; replaces `IssuesPanel.svelte` Delete), `DocEditor.svelte` (Create; replaces `IssueEditor.svelte` Delete), `DocStatusBadge.svelte` (Create; replaces `IssueStatusBadge.svelte` Delete)
- Scope: Unified Docs browser, template creator, tracking/ignore-fix controls, and TipTap+OpenUI editor.
- Changes: Group tree by `Specs`, `Issues`, `ADRs`, `Repo Docs`; add template picker + `Move to spec`; show `Tracked`/`Local only` toggle only when `trackingManaged` (`.wick/docs/**`), `Apply fix` banner for `git check-ignore` warnings with blast-radius preview and confirmation; extend `DocEditor` with soft validation of template section skeletons and allowed `openui` blocks; update `DocStatusBadge` for canonical statuses + `resolution`.

#### 21. `web/src/lib/issueEditor/{OpenUINode.ts,rawBlocks.ts}`, `web/src/lib/openui/{issueLibrary.ts,issueContext.ts}`, `web/src/lib/issueEditor/fixtures/{001,005}.md` (Modify)
- Scope: TipTap OpenUI node validation and editor fixtures.
- Changes: Enforce per-template allowed component lists (`issue`: `CodeDiff`, `Board`, `Callout`, `DataTable`, `MetricGrid`; `decisions`/`design`/`adr`/`guide` per template table) as non-blocking editor diagnostics and update `.wick/issues` references in fixtures `001.md` and `005.md`.

#### 22. `web/src/lib/plugins/slots.test.ts`, `web/src/lib/components/{SessionSplitPane.test.ts,ProjectBar.test.ts,SettingsMenu.test.ts,SubagentReport.test.ts}`, `web/src/lib/components/DocEditor.test.ts` (from `IssueEditor.test.ts`), `DocStatusBadge.test.ts` (from `IssueStatusBadge.test.ts`), `DocsPanel.test.ts` (from `IssuesPanel.test.ts`) (Modify/Rename)
- Scope: Web unit and component tests.
- Changes: Update panel id assertions (`'issues'` -> `'docs'`), `DocStatusBadge` canonical + legacy alias assertions, `DocEditor` template + fixture assertions, `DocsPanel` tracking/ignore-fix/move tests, and `SubagentReport.test.ts` fixture ticket path.

#### 23. `docs/guide/docs.md` (Create; replaces `docs/guide/issues.md` Delete), `docs/guide/build-status.md`, `docs/guide/README.md` (Modify)
- Scope: Outside-visible user & agent documentation (required by AGENTS.md).
- Changes: Document the Docs tab, `.wick/docs/` layout, five templates, `doc_create`, canonical statuses + resolutions, per-file tracking (`local: true`), `.git/info/exclude`, `ignore-fix`, pre-commit hook, and build-status path under `.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md`.

#### 24. `AGENTS.md`, `crates/api/AGENTS.md`, `web/AGENTS.md`, `GLOSSARY.md`, `CLAUDE.md`, `docs/agents/{domain,issue-tracker}.md` (Modify)
- Scope: Repository architecture/domain instructions and ubiquitous language.
- Changes: Redefine `Issue` and `Docs` in `GLOSSARY.md` (unified model, `.wick/docs/` layout); update `AGENTS.md`, `crates/api/AGENTS.md`, `web/AGENTS.md`, `CLAUDE.md`, and `docs/agents/{domain,issue-tracker}.md` for `.wick/docs/`, `docs` routes/tool/panel, and `.wick/docs/adr/`.

#### 25. `site/src/components/SiteFooter.astro` and `.wick/editor/pages/{issue-editor/boards/01-list-status.html,issue-openui/boards/01-issue-preview.html,landing-v2/boards/05-install.html}` (Modify)
- Scope: Marketing site footer and wickslate editor board references.
- Changes: Point `SiteFooter.astro:9` ADR link to `.wick/docs/adr` and update board examples from `.wick/issues/` and `docs/adr/` to `.wick/docs/`.

#### 26. `.wick/docs/adr/0001-*.md` .. `0090-*.md` (Moved via `git mv` from `docs/adr/`)
- Scope: All 90 ADRs (Q-B = `a`, D15).
- Changes: `git mv` every file from `docs/adr/` to `.wick/docs/adr/`, rewrite internal `docs/adr/` cross-links inside ADRs, and amend ADR 0090 to state that `local: true` / tracking toggle applies strictly to `.wick/docs/**`.

#### 27. `.wick/docs/issues/` (Migrated from `.wick/issues/`), `.wick/.gitignore` (Modify), `.wick/docs/specs/` (Migrated from active `.scratch/` folders)
- Scope: Workspace state migration (`.wick/issues/` 10 dirs, `.wick/.gitignore`, `.scratch/` 60 entries).
- Changes: Remove `issues/` line from `.wick/.gitignore`; `mv` + `git add` `.wick/issues/*` into `.wick/docs/issues/` (converting to canonical statuses/resolutions); move active `.scratch/` folders into `.wick/docs/specs/<slug>/` with per-ticket `issues/<NN>-<slug>/issue.md` folders; present the explicit `.scratch/` deletion list for User confirmation before deleting any `.scratch/` folder.

#### 28. `vendor/ember/*` (11 files), `.agents/skills/*` (9 files), `scripts/install-ember` (Modify)
- Scope: All ember and repo skills referencing `.scratch/`, `docs/adr/`, or `.wick/issues/`.
- Changes: Update `vendor/ember/{UPSTREAM.md,ember-audit/SKILL.md,ember-build/SKILL.md,ember-build/scripts/tickets,ember-comments/SKILL.md,ember-design/SKILL.md,ember-flow/SKILL.md,ember-grill/SKILL.md,ember-improve-codebase-architecture/SKILL.md,ember-slice/SKILL.md,ember-wayfind/SKILL.md}` and `.agents/skills/{wick-issues/SKILL.md,improve-codebase-architecture/SKILL.md,setup-matt-pocock-skills/{SKILL,domain,issue-tracker-local}.md,emberloop-rs-session-diagnostics/{references/skill-usage-audit.md,scripts/ember_compliance.py},emberloop-rs-ship-workflow/references/{repo-edits-and-commits,shared-tree-commits}.md}` to use `.wick/docs/`, `doc_create`, canonical statuses, and per-ticket folders; re-run `scripts/install-ember` to sync `$HOME/.agents/skills`.

### Verification plan

- **Per-crate Rust tests (one filter per `cargo test` invocation):**
  - `cargo test -p wick-core`
  - `cargo test -p prompts`
  - `cargo test -p tools`
  - `cargo test -p api docs`
  - `cargo test -p api build`
  - `cargo test -p api openapi`
  - `cargo test -p daemon`
- **Web checks & visual verification:**
  - `bun --cwd web run check` (`svelte-check --incremental` + `fallow`)
  - `bun --cwd web test`
  - `bun --cwd web run build`
  - `browser-python` screenshots at `1280x800` and `390x844` verifying the `Docs` tab tree (`Specs`, `Issues`, `ADRs`, `Repo Docs`), `Tracked`/`Local only` toggle on `.wick/docs/**`, absence of toggle on `Repo Docs`, `Apply fix` ignore-conflict banner, `DocStatusBadge` rendering, and mobile tab switching.
- **Full repository check:**
  - `scripts/check` (`fmt`, `deny`, `machete`, `comments`, `clippy`, `openapi`, `generated`, `icons`, `wire-diff`, Rust & Web tests).
- **Grep gate (`git grep --untracked -nE`):**
  - Run `git grep --untracked -nE '\.scratch|docs/adr|\.wick/issues' -- . ':!.git/**'` after Phase 4 migration.
  - Expected: `0` hits outside explicit historical/upstream allowlist (`design.md`, `specs/compression/compression-pipeline-design.md`, `docs/guide/docs.md` migration note if any, and historical ADR body notes explicitly recording the move from `docs/adr/` or `.scratch/`).
