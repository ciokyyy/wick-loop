---
title: Docs
description: Organize Project specs, Issues, ADRs, guides and repo docs under .wick/docs/, toggle per-file git tracking, and resolve ignore rules.
sidebar:
  order: 5
---

# Docs

Wick stores Project specifications, loose Issues, ADRs, guides and notes under `<Project root>/.wick/docs/`, and discovers existing repository Markdown files in place so humans and agents share one Docs tree.

## Storage layout

Managed Docs live under `.wick/docs/`:

```
.wick/docs/
  specs/<slug>/
    decisions.md
    design.md
    build-log.md              # type: note
    issues/<NN>-<slug>/
      issue.md
      attachments/<name>.<ext>
  issues/<NNN>-<slug>/        # loose Issues
    issue.md
    attachments/<name>.<ext>
  adr/NNNN-<slug>.md          # Architecture Decision Records
  guides/<slug>.md
```

Repository Docs are discovered and edited in place (never moved into `.wick/docs/`):

- `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`
- `docs/**/*.md`

Frontmatter uses lowercase keys (`title`, `status`, `resolution`, `local`, `type`, `blocked_by`, ...). Unknown keys are preserved on save, and `local` is omitted unless `local: true`.

### Canonical statuses and aliases

Normalized status values are:

- `open`
- `in-progress`
- `blocked`
- `done`

Optional `resolution` values are `fixed`, `accepted`, and `parked`. Legacy aliases (`todo` -> `open`, `in-review` / `waiting-approval` -> `in-progress`, `fixed` -> `done` + `resolution: fixed`, `accepted` -> `done` + `resolution: accepted`, `parked` -> `blocked` + `resolution: parked`) normalize on read.

## HTTP API

All endpoints live under `/api/projects/{id}/docs`:

- `GET /api/projects/{id}/docs`: list managed and repo Docs (`DocSummaryDto`), running one batched `git check-ignore -v --no-index -z` across tracked `.wick/docs/**` files.
- `POST /api/projects/{id}/docs`: scaffold a new Doc from one of the five templates (`decisions`, `design`, `issue`, `adr`, `guide`) under `.wick/docs/` (`201 DocDto`; `409` if a singleton file exists). Does not write `.wick/.gitignore`.
- `GET /api/projects/{id}/docs/item?path=<rel>`: read a managed or repo Doc (`DocDto` with `text`, `version`, and `ignoreHits`).
- `PUT /api/projects/{id}/docs/item`: update a Doc with `baseVersion` conflict checking (`409` unless `force: true`; `256 KiB` text cap). Rejects `local: true` frontmatter on repo Docs with `400`.
- `POST /api/projects/{id}/docs/move`: move a loose Issue folder (`.wick/docs/issues/<NNN>-<slug>/` with `issue.md` and `attachments/`) into `.wick/docs/specs/<spec>/issues/<NN>-<slug>/`, updating `.git/info/exclude` if `local: true`.
- `POST /api/projects/{id}/docs/tracking`: toggle `local` on a `.wick/docs/**` file (`400` for repo Docs; `409` on stale `baseVersion`).
- `GET /api/projects/{id}/docs/ignore-fix?path=<rel>`: inspect the matching ignore rule (`source`, `line`, `pattern`) and blast radius (`affectedPaths`).
- `POST /api/projects/{id}/docs/ignore-fix`: verify `{path, source, line, baseVersion, edit}` against `git check-ignore` and atomically update the ignore file (`409` if the rule or file changed).
- `POST /api/projects/{id}/docs/attachments`: attach a PNG, JPEG, WebP or GIF (max `10 MiB`) to a loose or spec Issue under `<ticket-dir>/attachments/` (and `originals/`).

## `doc_create` tool

Agents scaffold new Docs with the `doc_create` bridge tool, available to Elephant, Reviewer and Worker roles only:

```
tools.doc_create(template, slug, title=None, spec=None, local=False) -> DocCreateResult
```

`template` is one of the five built-in templates. `slug` must be a lowercase slug (letters, digits and single hyphens, at most 64 characters). `title` defaults to `slug`. `local=True` adds `local: true` to frontmatter, syncs the `# >>> wick-docs-local` block in `.git/info/exclude` and installs the pre-commit hook. With `local=False` the tool runs `git check-ignore -v --no-index -z` on the new file and reports each matching rule in `.warnings` and the tool text as `<ignore_file>:<line> <pattern>`.

`DocCreateResult` exposes `.path` (relative to Project root), `.tag`, `.template`, `.local` and `.warnings`. The tool refuses to overwrite an existing singleton file (`decisions`, `design` or `guide`), allocates the next number for loose and spec Issues and ADRs, and records the written file in the seen-line store so a following `edit` needs no extra `read`. It never writes `.wick/.gitignore`; with `local=True` it also updates `.git/info/exclude` and installs the pre-commit hook.

For example, `tools.doc_create("issue", "retry-budget", spec="caching")` writes `.wick/docs/specs/caching/issues/01-retry-budget/issue.md` and returns a `DocCreateResult` with that `.path` and a seen-line `.tag`.

### Built-in templates

| Template | Destination | Required headings | Allowed OpenUI components |
| --- | --- | --- | --- |
| `decisions` | `.wick/docs/specs/<spec>/decisions.md` (`spec` defaults to `slug`) | `## Problem`, `## Facts`, `## Decisions`, `## Open questions` | `Callout`, `DataTable`, `MetricGrid`, `ActionBar` |
| `design` | `.wick/docs/specs/<spec>/design.md` (`spec` defaults to `slug`) | `## Overview`, `## The problem`, `## Goals`, `## Non-goals`, `## Open questions`, `## Critical user journeys`, `## Technical plan`, `## Alternatives considered`, `## Risks & Limits`, `## Detailed implementation plan` | `Callout`, `DataTable`, `MetricGrid`, `BarChart`, `ActionBar` |
| `issue` | `.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md`, or `.wick/docs/issues/<NNN>-<slug>/issue.md` without `spec` | `## Problem`, `## Acceptance`, `## Notes` (a loose Issue without `spec` needs only `## Problem`) | `CodeDiff`, `Board`, `Callout`, `DataTable`, `MetricGrid`, `Grill` |
| `adr` | `.wick/docs/adr/<NNNN>-<slug>.md` | none (`# title` plus 1-3 sentences) | `Callout`, `DataTable` |
| `guide` | `.wick/docs/guides/<slug>.md` | `## Overview`, `## Usage`, `## Example` | `Callout`, `DataTable`, `MetricGrid`, `ActionBar` |

## Per-file git tracking

Only Docs under `.wick/docs/**` support `local: true` tracking:

1. **Tracked -> Local only**: sets `local: true` in frontmatter, writes the path (and `<ticket-dir>/` for `issue.md`) into the `# >>> wick-docs-local` block in `$(git rev-parse --git-path info/exclude)` under `<git-common-dir>/wick-docs-exclude.lock`, installs the `.git/hooks/pre-commit` guard (from `.githooks/pre-commit`, chaining any prior user hook via `pre-commit.wick-user`), and runs `git rm --cached -- <path>`. If `HEAD:<path>` exists in git history, the response carries a warning that the next commit deletes the Doc for other clones while git history retains earlier versions.
2. **Local only -> Tracked**: removes `local`, removes the path from `.git/info/exclude` while preserving entries from other worktrees, runs `git check-ignore -v --no-index -z`, and stages the file with `git add` when not ignored.
3. **Startup sync**: `Daemon::open`, `POST /api/projects`, and `POST /api/projects/clone` run `startup_sync` so `.git/info/exclude` and the pre-commit hook stay in sync whenever `.wick/docs/` or a managed exclude block exists.

## Docs tab in the Web UI

The built-in `Docs` session panel (`docs` `session.rightPanel` item, `mobile: "tab"`) lists every Doc the project owns, grouped into:

- **Specs**: each spec's `decisions.md`, `design.md`, `build-log.md`, and `issues/` tree.
- **Issues**: loose Issues under `.wick/docs/issues/`.
- **ADRs**: architecture decision records.
- **Guides**: guide docs such as this page.
- **Repo Docs**: discovered repository Markdown (`README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`, `docs/**`).

`New` creates a Doc from one of the five templates (`decisions`, `design`, `issue`, `adr`, `guide`); the title is required, Spec-scoped templates show a Spec slug field, and the body is optional. Managed Docs under `.wick/docs/**` also offer a `Local only` switch (`CreateDocRequest.local`), while Repo Docs never do. Rows and the detail header show a `DocStatusBadge` with the canonical status (`open`, `in-progress`, `blocked`, `done`) plus an optional resolution badge (`fixed`, `accepted`, `parked`), normalizing legacy aliases through `lib/docs.ts`; ignored Docs show an `Ignored` pill.

`DocEditor` checks the active template while editing and shows non-blocking amber diagnostics (`role="status"`) for missing required H2 sections and OpenUI components outside the template's allowed set; `build-log.md` notes and Repo Docs have no template checks. The detail header shows a `Tracked` switch only for tracking-managed `.wick/docs/**` Docs; toggling it calls `setDocTracking` with the current `baseVersion` and surfaces the history warning or 409 force retry. Repo Docs show a read-only `Tracked` pill with no switch. A loose Issue under `.wick/docs/issues/` has a `Move to spec` field that calls `moveDoc`. When the current Doc has `ignoreHits`, an ignore-fix banner shows the rule `source:line`, blast-radius file count, and a client-side proposed ignore-file edit; nothing changes until `Apply fix` then `Confirm apply` calls `applyIgnoreFix`.

The Source toggle edits the whole Markdown file, and the default editor is the rich body editor. On compact screens the panel skips the generic panel header and keeps touch targets at least 44px high.
