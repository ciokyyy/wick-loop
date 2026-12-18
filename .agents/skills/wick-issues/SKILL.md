---
name: wick-issues
description: Use when fixing a Wick Issue, filing one by hand, or orchestrating a fix with Scouts, Workers and Reviewers.
metadata:
  origin: agent
---

# Wick Issues

An Issue is a bug or change the user files in the Session right panel's Issues tab. It is a folder in the Project root:

```
.wick/issues/<NNN>-<slug>/
  issue.md
  attachments/<name>.<ext>
  attachments/originals/<stem>.<ext>
```

The user starts the fix; no agent claims an Issue. The Fix button inserts this instruction into the Session composer, and it is the contract for every agent. If this skill and the Fix text differ, the Fix text wins:

```
Fix the issue in .wick/issues/NNN-slug/issue.md. Read it and view its images with read. When done, set status: fixed in its frontmatter and append a "## Fix notes" section.
```

## Issue layout

`issue.md` holds two frontmatter fields and the markdown body:

```markdown
---
title: Composer loses focus
status: open
---

body
```

- `title` is one line.
- `status` is one of `open`, `waiting-approval`, `accepted` or `fixed`. Unknown values read as `open`. The Issues UI hides status pills.
- `NNN` is the next free number; the slug is lowercased ASCII alphanumerics and `-`, at most 40 characters, `issue` when empty. Add `issues/` to `.wick/.gitignore` when it is missing.
- The body links images relative to the Issue folder: `![shot](attachments/shot.png)`. `attachments/originals/` keeps untouched originals for redrawing; never link them from `issue.md`.
- Attachment names are lowercased with every character outside `[a-z0-9._-]` replaced by `-`; the extension is `.png`, `.jpg`, `.jpeg`, `.webp` or `.gif`; each decoded image is at most 10 MiB.

## Approval workflow

Report and questions come first; implementation waits for the user's Accept.

1. Read `issue.md` and investigate. If the Issue needs a proposal, recommendation or answers to questions, write the report/recommendation/questions into `issue.md` (with any `CodeDiff` or `Board` blocks; see below) and set `status: waiting-approval`.
2. Stop and wait for the user to review Preview and press **Accept** in the Issues panel. Accept rewrites `status:` to `accepted` using the normal versioned save path. Never set `accepted` yourself.
3. After `status: accepted`, implement the change, set `status: fixed` and append `## Fix notes` with what changed and what was verified. If the Issue was already approved or is a plain `open` bug with no proposal needed, implement and set `fixed` directly.

## Issue OpenUI components

`issue.md` stays Markdown with fenced ```` ```openui ```` blocks. Preview renders the six general components (`MetricGrid`, `DataTable`, `Callout`, `BarChart`, `ActionBar`, `Grill`) plus two Issue-only components. Unknown/invalid/incomplete blocks fall back to raw source; never rely on raw HTML injection.

- `ActionBar(actions)` inserts the clicked action's `prompt` into the Session composer. It never auto-sends and never edits `issue.md`.
- `Grill(title, questions)` asks interactive questions. Submitting appends the answers to `issue.md` under `## Answers` and saves through the Issue PUT/version path. Status stays `waiting-approval`; Accept remains a separate user action. A save conflict keeps the appended text in the editor and shows the normal conflict bar.
- `CodeDiff(files)` shows proposed code changes for review, read-only and with no Apply button. `files` is a non-empty array of `{path, diff?, before?, after?, language?}`; `path` is shown verbatim, and `before`/`after` generate a unified diff when `diff` is absent. Use it for code proposals in the report.
- `Board(page, board, title?, height?)` embeds a live read-only wickslate editor board in Preview through a sandboxed iframe. `page` and `board` must be safe slugs without `/`, `\` or `..`; `height` is clamped to 200–800 (default 420); `title` defaults to the board title from `page.json`. The header opens the Editor panel for that page. Missing/disabled plugin or missing/unsafe board renders an inline error card.

For UI-related work, write the board under `<project>/.wick/editor/pages/<page>/page.json` and `boards/<file>.html` using the wickslate skill and its safety rules (no script/style/`on*`/`javascript:`/`data:text/html`; partials are allowed), then include a `Board(...)` block in the Issue report or question. Do not use the old `wickslate::<page>/<board>` Markdown syntax.

## Filing an Issue by hand

1. Pick the next free number and a slug from the title, and create `.wick/issues/<NNN>-<slug>/`.
2. Write `issue.md` with `title`, `status: open` and the body. For a UI proposal, write the board under `.wick/editor/pages/<page>/` first and include a fenced `openui` block with `root = Board("<page>", "<board>")`.
3. Put images in `attachments/` and link them as `![alt](attachments/<name>)`. Done when every linked file exists in `attachments/` and `.wick/.gitignore` ignores `issues/`.

## Fixing an Issue

1. Read `issue.md`, then view each linked image with `read`. `read` refuses when the model has no image input. Done when every linked image has been opened.
2. Check `status:`. If `waiting-approval`, write or refine the report/questions and wait for the user's Accept before implementing. If `accepted` (or a plain `open` fix needing no approval), continue.
3. Find the root cause in the Project and fix it.
4. Set `status: fixed` in the frontmatter (keep `title`) and append a `## Fix notes` section with what changed and what you verified. Done when `issue.md` holds both.

## Orchestrating a fix

The Session where the user inserts the Fix text is the orchestrator. It reads only its Workers' reports.

1. Spawn Scouts to investigate the Issue and report the root cause. A Scout is read-only and starts nothing.
2. If the Issue needs user decisions, write the report and questions, set `status: waiting-approval`, and wait for Accept before spawning fix Workers.
3. Spawn Workers to fix. Each Worker follows "Fixing an Issue"; when it starts a Reviewer, it passes the Issue's `issue.md` as `ticketPath` and a one-line `startingPoint`.
4. A Worker may start only `spec`, `standards` or `design` Reviewers (singleton per Worker and role); another role answers `400 Workers can start only spec, standards or design reviewers`. A Worker collects every Reviewer's report before it calls `submit`. Scouts, Reviewers and Goldfish start nothing; depth stops at 2.
5. The orchestrator does not steer, stop or fetch the result of a Reviewer; it acts on the Worker's report. Stopping a Worker also stops its running Reviewers.
