---
name: wick-issues
description: Use when fixing a Wick Issue, filing one by hand, or orchestrating a fix with Scouts, Workers and Reviewers.
metadata:
  origin: agent
---

# Wick Issues

An Issue is a bug or change tracked as a managed Doc in the Docs tab. Loose Issues live in a folder in the Project root:

```
.wick/docs/issues/<NNN>-<slug>/
  issue.md
  attachments/<name>.<ext>
  attachments/originals/<stem>.<ext>
```

Spec-scoped tickets live at `.wick/docs/specs/<slug>/issues/<NN>-<slug>/issue.md` and follow the same frontmatter and Fix contract. The user starts the fix; no agent claims an Issue. The Fix button inserts this instruction into the Session composer, and it is the contract for every agent. If this skill and the Fix text differ, the Fix text wins:

```
Fix the issue in .wick/docs/issues/NNN-slug/issue.md. Read it and view its images with read. When done, set status: done and resolution: fixed in its frontmatter and append a "## Fix notes" section.
```

## Issue layout

`issue.md` holds leading YAML frontmatter and the markdown body:

```markdown
---
title: Composer loses focus
status: open
---

body
```

- `title` is one line.
- `status` is one of `open`, `in-progress`, `blocked` or `done`, with optional `resolution` one of `fixed`, `accepted` or `parked`. Legacy aliases normalize on read. The Docs UI shows the status badge.
- `NNN` is the next free number; the slug is lowercased ASCII alphanumerics and `-`, at most 40 characters, `issue` when empty. Managed Docs under `.wick/docs/**` are tracked by default; the Docs panel Tracked/Local toggle writes `.git/info/exclude`, never `.wick/.gitignore`.
- The body links images relative to the Issue folder: `![shot](attachments/shot.png)`. `attachments/originals/` keeps untouched originals for redrawing; never link them from `issue.md`.
- Attachment names are lowercased with every character outside `[a-z0-9._-]` replaced by `-`; the extension is `.png`, `.jpg`, `.jpeg`, `.webp` or `.gif`; each decoded image is at most 10 MiB.

## Approval workflow

Report and questions come first; implementation waits for the user's Accept.

1. Read `issue.md` and investigate. If the Issue needs a proposal, recommendation or answers to questions, write the report/recommendation/questions into `issue.md` (with any `CodeDiff` or `Board` blocks; see below) and set `status: in-progress`.
2. Stop and wait for the user to review Preview and press **Accept** in the Docs panel. Accept rewrites `status: done` and `resolution: accepted` using the normal versioned save path. Never set `accepted` yourself.
3. After `resolution: accepted`, implement the change, set `status: done` and `resolution: fixed`, and append `## Fix notes` with what changed and what was verified. If the Issue was already approved or is a plain `open` bug with no proposal needed, implement and set `status: done` and `resolution: fixed` directly.

## Issue OpenUI components

`issue.md` stays Markdown with fenced ```` ```openui ```` blocks. Preview renders the six general components (`MetricGrid`, `DataTable`, `Callout`, `BarChart`, `ActionBar`, `Grill`) plus two Issue-only components. Unknown/invalid/incomplete blocks fall back to raw source; never rely on raw HTML injection.

- `ActionBar(actions)` inserts the clicked action's `prompt` into the Session composer. It never auto-sends and never edits `issue.md`.
- `Grill(title, questions)` asks interactive questions. Submitting appends the answers to `issue.md` under `## Answers` and saves through the Doc PUT/version path. Status stays `in-progress`; Accept remains a separate user action. A save conflict keeps the appended text in the editor and shows the normal conflict bar.
- `CodeDiff(files)` shows proposed code changes for review, read-only and with no Apply button. `files` is a non-empty array of `{path, diff?, before?, after?, language?}`; `path` is shown verbatim, and `before`/`after` generate a unified diff when `diff` is absent. Use it for code proposals in the report.
- `Board(page, board, title?, height?)` embeds a live read-only wickslate editor board in Preview through a sandboxed iframe. `page` and `board` must be safe slugs without `/`, `\` or `..`; `height` is clamped to 200–800 (default 420); `title` defaults to the board title from `page.json`. The header opens the Editor panel for that page. Missing/disabled plugin or missing/unsafe board renders an inline error card.

For UI-related work, write the board under `<project>/.wick/editor/pages/<page>/page.json` and `boards/<file>.html` using the wickslate skill and its safety rules (no script/style/`on*`/`javascript:`/`data:text/html`; partials are allowed), then include a `Board(...)` block in the Issue report or question. Do not use the old `wickslate::<page>/<board>` Markdown syntax.

## Filing an Issue by hand

1. Pick a slug from the title; use `doc_create(template="issue", slug=...)` when the tool is available, or create `.wick/docs/issues/<NNN>-<slug>/` with the next free number by hand.
2. Write `issue.md` with `title`, `status: open` and the body. For a UI proposal, write the board under `.wick/editor/pages/<page>/` first and include a fenced `openui` block with `root = Board("<page>", "<board>")`.
3. Put images in `attachments/` and link them as `![alt](attachments/<name>)`. Done when every linked file exists in `attachments/`.

## Fixing an Issue

1. Read `issue.md`, then view each linked image with `read`. `read` refuses when the model has no image input. Done when every linked image has been opened.
2. Check `status:`. If `in-progress`, write or refine the report/questions and wait for the user's Accept before implementing. If `blocked` with `resolution: parked`, wait for a user decision. If `done` with `resolution: accepted` (or a plain `open` fix needing no approval), continue.
3. Find the root cause in the Project and fix it.
4. Set `status: done` and `resolution: fixed` in the frontmatter (keep `title`) and append a `## Fix notes` section with what changed and what you verified. Done when `issue.md` holds both.

## Orchestrating a fix

The Session where the user inserts the Fix text is the orchestrator. It reads only its Workers' reports.

1. Spawn Scouts to investigate the Issue and report the root cause. A Scout is read-only and starts nothing.
2. If the Issue needs user decisions, write the report and questions, set `status: in-progress`, and wait for Accept before spawning fix Workers.
3. Spawn Workers to fix. Each Worker follows "Fixing an Issue"; when it starts a Reviewer, it passes the Issue's `issue.md` as `ticketPath` and a one-line `startingPoint`.
4. A Worker may start only `spec`, `standards` or `design` Reviewers (singleton per Worker and role); another role answers `400 Workers can start only spec, standards or design reviewers`. A Worker collects every Reviewer's report before it calls `submit`. Scouts, Reviewers and Goldfish start nothing; depth stops at 2.
5. The orchestrator does not steer, stop or fetch the result of a Reviewer; it acts on the Worker's report. Stopping a Worker also stops its running Reviewers.
