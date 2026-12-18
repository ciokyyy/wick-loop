# Issues

An Issue is a bug or change you file in the Issues page of a Session's right panel, without leaving the Session. It lives as a folder in the Project:

```
.wick/issues/<NNN>-<slug>/
  issue.md
  attachments/<name>.<ext>
  attachments/originals/<stem>.<ext>
```

The agent reads and edits `issue.md` as a plain markdown file, and the panel shows its edits within 5 seconds. You start the fix yourself; no agent claims an Issue.

## Layout and frontmatter

`issue.md` holds two frontmatter fields and the markdown body:

```markdown
---
title: Composer loses focus
status: open
---

The composer loses focus after sending a message.

![Composer loses focus](attachments/composer.png)
```

- `title` is one line and a missing title falls back to the folder name.
- `status` is one of `open`, `waiting-approval`, `accepted` or `fixed`. Unknown values read as `open`, so hand edits never fail to load. The Issues list and detail header do not show status pills.
- `issue.md` text is capped at 256 KiB.
- The daemon assigns `NNN` as the next free number and builds the slug from the title: lowercased ASCII alphanumerics and `-`, at most 40 characters, `issue` when empty.
- The body links images relative to the Issue folder, as `![alt](attachments/<name>)`. `attachments/originals/` keeps the untouched source image for redrawing; `issue.md` never links it.
- The first create adds `issues/` to `.wick/.gitignore`, so Issues and screenshots stay out of git.
- Attachment names are lowercased and every character outside `[a-z0-9._-]` becomes `-`; the extension must be `.png`, `.jpg`, `.jpeg`, `.webp` or `.gif`. Each image is at most 10 MiB. Names with a path separator, `..` or a control character are refused and nothing is written.

## Approval workflow

Issues use a simple status lifecycle for agent proposals and questions:

1. The agent reads `issue.md` and investigates.
2. When the Issue needs a proposal, recommendation or answers to questions, the agent writes the report and questions into `issue.md` and sets `status: waiting-approval`. It does not implement yet.
3. The user reviews the proposal and questions in Preview. When ready, the user presses **Accept**. The panel shows Accept only for a `waiting-approval` Issue; the button rewrites the frontmatter `status:` line to `accepted`, preserves the body, and saves using the Issue's current version. A `409` shows the normal conflict bar with **Reload (discard mine)** and **Overwrite with mine**.
4. After the user accepts, the agent implements the change, sets `status: fixed` and appends a `## Fix notes` section.

Grill answers do not accept an Issue; Accept remains a separate user action.

## File and edit an Issue

Open Issues from the Session sidebar. On phones (900 px or narrower) it works like Editor: choose Issues under Session pages and it fills the screen as a panel.

- The list shows each Issue's number and title, newest number first, with a **New** button. Status pills are hidden.
- Select an Issue to edit its text. **Edit** and **Preview** switch between the textarea and the rendered Preview; Preview renders Markdown, images and fenced OpenUI component blocks.
- The panel checks for changes every 5 seconds and on **Refresh**. If the agent edits the file while you have unsaved text, the panel keeps your text and shows "Changed on disk". Save then answers `409` and offers **Reload (discard mine)** and **Overwrite with mine** (a forced save).
- When `plugin.transcribe` is enabled, the mic beside **Title** (new Issue) or **Description** dictates into that field. Speech stays in the editor until Save; a failed transcription offers Retry or Discard.
- A new Issue is created on its first **Save** or **Attach**; Attach on an unsaved Issue first creates it, so a title is required.
- There is no delete button. To reopen an Issue, edit `status:` in the text.

## Issue OpenUI components

`issue.md` stays Markdown with fenced ```` ```openui ```` blocks. Preview splits Markdown from those blocks and renders them with the general OpenUI components plus two Issue-only components. Unknown components, invalid props, incomplete blocks and malformed component data fall back to the raw `openui` source. Editor mode always remains the `issue.md` textarea. No raw component HTML is injected into the app DOM.

The general components have the same schemas as Feed:

- `MetricGrid` — read-only KPI cards with optional deltas.
- `DataTable` — read-only table with column headers and numeric alignment.
- `Callout` — info, ok, warn or error note.
- `BarChart` — horizontal bar chart with labels, values and optional percentages.
- `ActionBar(actions)` — a row of buttons. Clicking a button inserts its `prompt` into the current Session composer; it never auto-sends and never edits `issue.md`.
- `Grill(title, questions)` — interactive questions with options, custom answers, skip and a final broader clarification. Submitting appends the formatted answers to `issue.md` under `## Answers` and saves through the existing Issue PUT/version path. Status stays `waiting-approval`; on a save conflict the appended text stays in the editor and the normal conflict bar appears.

### CodeDiff

`CodeDiff(files)` shows proposed code changes for review. It is read-only and has no Apply or Revert button.

```openui
root = CodeDiff([{path: "web/src/lib/issues.ts", language: "ts", diff: "@@ -10,4 +10,8 @@\n-const status = 'open';\n+const status = 'accepted';"}])
```

- `files` is a non-empty array of objects.
- `path` is required and shown verbatim in the file header.
- `diff` is an optional unified diff rendered as supplied.
- `before` and `after` are optional source texts. When `diff` is absent they generate a unified diff; an omitted side represents an added or deleted file.
- `language` is an optional label/highlight hint.
- Preview renders a **Proposed changes** stack with one card per file, diff add/delete/hunk colors, syntax highlighting and horizontal scrolling. Invalid or empty files fall back to raw source.

### Board

`Board(page, board, title?, height?)` embeds a live read-only wickslate editor board inside an Issue proposal.

```openui
root = Board("session-sidebar", "01-phone-session", "Phone session header", 520)
```

- `page` and `board` are the page slug and board id from `<project>/.wick/editor/pages/<page>/page.json`. Both are validated and cannot contain `/`, `\` or `..`.
- `title` is the header label; when omitted, Preview uses the board title from `page.json`.
- `height` is in pixels, clamped to 200–800, default 420.
- The card header shows the title, a `Read-only` label and an Editor action; clicking the header opens the Editor panel for that page.
- The body is a `sandbox="allow-scripts"` iframe (no same-origin) pointed at the wickslate single-board embed route for the active project. The plugin applies its normal safety checks, theme, fonts and file watcher. Board HTML never enters the app DOM.
- A disabled wickslate plugin, missing project, invalid reference, missing page/board or unsafe board shows an inline error card instead of a broken iframe.

For UI-related work, write the board under `.wick/editor/pages/<page>/` using the wickslate skill, then reference it in the Issue report or question with a `Board(...)` OpenUI block. The older proposed `wickslate::<page>/<board>` Markdown syntax is not used.

## Attach an image and draw marks

Pick an image, then use the drawing tools: **circle** (drag a box), **arrow** (drag a line) and **freehand** (drag a path). **Undo** removes the last mark and **Clear** removes all marks. **Attach** stores the image.

- With marks, the panel bakes them into one PNG on a canvas, stores that as `attachments/<stem>.png` and keeps the untouched source in `attachments/originals/<stem>.<original extension>`. If the baked PNG is over 9 MiB the canvas is scaled by 0.75 and re-encoded up to 4 times, and the panel states the new size; if it still does not fit, Attach is refused.
- Without marks, the picked bytes are stored unchanged and `originals/` is not touched.
- The image is max 10 MiB. The preview rewrites `![alt](attachments/...)` to a file link so the panel can show it.

## Fix button

**Fix** inserts an instruction for the agent at the composer caret of the current Session and focuses the composer. Nothing is sent: you edit the text and send it. The inserted text is:

```
Fix the issue in .wick/issues/NNN-slug/issue.md. Read it and view its images with read. When done, set status: fixed in its frontmatter and append a "## Fix notes" section.
```

That text is the contract for finishing an Issue. The `wick-issues` skill adds the filing layout, the report-then-accept approval step and the Issue OpenUI vocabulary; if the two differ, the Fix text wins. The Session is busy while it fixes. The agent opens the image with `read`, which needs a model with image input.

## Agent protocol and Reviewers

The `wick-issues` skill tells an agent how to work an Issue:

- The Session where you send the Fix text is the orchestrator. It spawns Scouts to investigate, then Workers to fix.
- Before implementing a proposal or a change that needs user decisions, the agent writes its report, recommendation and questions into `issue.md`, sets `status: waiting-approval` and waits for the user to press **Accept** (`status: accepted`). After acceptance it implements the change, sets `status: fixed` and appends `## Fix notes` saying what changed and what was verified.
- UI work uses the wickslate board workflow in the skill and a `Board(...)` block in `issue.md`; the user reviews the live embed in Preview and presses **Accept** separately from Grill answers.
- A Worker may start its own `spec`, `standards` and `design` Reviewers, singleton per Worker and role. It gives a Reviewer the Issue's `issue.md` as the ticket path and a one-line starting point, and collects every Reviewer report before it submits.
- Scouts, Reviewers and Goldfish start nothing; depth stops at 2. The orchestrator cannot steer, stop or fetch the result of a Reviewer; it reads only its Worker's report. Stopping a Worker also stops its running Reviewers.

## Example

A Session's composer loses focus after sending. In the Session:

1. Open Issues from the Session sidebar, press **New**, and enter the title "Composer loses focus" and a one-paragraph body.
2. Pick the screenshot, draw a circle around the empty composer and an arrow at the send button, then press **Attach**.
3. Press **Save**. The Project now holds `.wick/issues/001-composer-loses-focus/issue.md`, `attachments/composer.png` with the marks baked in, and `attachments/originals/composer.png` with the untouched screenshot.
4. Press **Fix**, review the instruction in the composer, and send it.

For a proposal, the Session reads `issue.md`, views the image with `read`, writes its report and questions (and a `CodeDiff` or `Board` block when useful), sets `status: waiting-approval`, and waits. You read Preview and press **Accept**; the panel saves `status: accepted`. The Session then fixes the focus bug, changes `status` to `fixed`, and appends a `## Fix notes` section. The panel shows `fixed` within 5 seconds. For a larger fix, the Session spawns a Scout and a Worker; the Worker starts a `spec` Reviewer, waits for its report, then submits, and the orchestrator sees only the Worker's report.
