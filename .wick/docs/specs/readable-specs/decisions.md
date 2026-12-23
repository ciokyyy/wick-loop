# Readable specs: decisions

## Problem
User: specs, tickets and similar should be easy to read by humans and AIs for plan verification; people (Anthropic among them) say they should be HTML. Today only Issues have a rendered view, and it is separate. Idea: since Wick has the Editor, add templates the AI uses to render these documents, plus custom ones later.

## Facts
- Ember artifacts are plain Markdown in `.scratch/<slug>/`: `decisions.md` (grill), `design.md` (design), `README.md` + `issues/<NN>-<slug>.md` (slice). No rendered view in Wick.
- Issues: `.wick/issues/<NNN>-slug/issue.md`, API `crates/api/src/issues.rs`, panel `web/src/lib/components/IssuesPanel.svelte`. Issue 005 (fixed, accepted) decided: keep Markdown as source, render `openui` fenced blocks as components (`splitOpenUIBlocks`, `OpenUIBlock`, issue library with `CodeDiff`, `Board`, `Grill`, `ActionBar`); raw HTML bodies rejected (worse editing and agent diffs, sanitizing everywhere).
- Wickslate Editor: pages `.wick/editor/pages/<slug>/page.json` + `boards/*.html` (Tailwind, no script), view-only plugin; `Board` embed already exists for Issues.
- Some prototypes are already standalone HTML (`.scratch/add-provider/index.html`, uses CDN Tailwind + script).
- `IssueEditor.svelte` is already a TipTap WYSIWYG editor (`@tiptap/core` 3.35.3, `tiptap-markdown` 0.9.0) that saves Markdown and shows `openui` blocks as nodes (`web/src/lib/issueEditor/OpenUINode.ts`, `rawBlocks.ts`).
- Both `.scratch/` (`.gitignore:7`) and `.wick/issues/` (`.wick/.gitignore:2`) are git-ignored; `docs/` is tracked.
- Migration surface: 88 ADRs in `docs/adr/`, 53 folders in `.scratch/`; `docs/adr` and `.scratch` paths are named in vendor/ember/*/SKILL.md (ember-flow, grill, design, slice, comments, improve-codebase-architecture), CLAUDE.md, AGENTS.md, docs/agents/domain.md and code comments in crates/harness-agy, crates/harness-acp. `.wick/.gitignore` ignores `files/` and `issues/`.
- Skill files naming `.scratch`, `docs/adr` or `.wick/issues`: vendor/ember (flow, grill, design, slice, audit, build incl. `scripts/tickets`, wayfind, comments, improve-codebase-architecture, UPSTREAM.md), .agents/skills (wick-issues, improve-codebase-architecture, setup-matt-pocock-skills, emberloop-rs-ship-workflow references, emberloop-rs-session-diagnostics incl. `scripts/ember_compliance.py`). vendor/ember is project-owned (UPSTREAM.md: upstream ideas merged by hand), so it is edited in place.
- Git ignore findings (tested, git 2.47.3, temp repo): `.gitignore` is static patterns only, no includes or conditions; `.gitattributes` filters change content, cannot ignore. `.git/info/exclude` takes the same patterns, is never committed, and is shared by every worktree of the clone (`git rev-parse --git-path info/exclude` resolves to the main `.git/info/exclude`); a path listed there showed as ignored in both the main tree and a linked worktree. A committed `.gitignore` listing local files would publish their names.
- Existing ignore rules can hide tracked Docs: `git check-ignore -v --no-index` shows `.wick/.gitignore:2:issues/` already ignores `.wick/docs/issues/001-a.md` and `.wick/docs/specs/x/issues/01-a.md` (unanchored pattern). Git cannot re-include a file with `!` when a parent folder is excluded.
## Decisions
- D1: Source stays Markdown with `openui` component blocks; Wick renders it as rich HTML (same as Issues).
- D2: Every Markdown doc gets it: ember artifacts, Issues, docs/guide, ADRs.
- D3: A new place in Wick for these documents. User: "New spec and decisions call it". Name pending (Q7). (changed: named Docs, see D8.)
- D4: A template is a per-type section skeleton plus allowed components (e.g. decisions: Problem, Facts, Decisions table, open questions as Grill).
- D5: v1 ships Wick templates only; Project templates are a later step.
- D6: Issues and ember tickets merge. User: "Issues become tickets instead we call it specs decisions and issues and it becomes it's own unified editor".
- D7: `.scratch/` goes away; every skill artifact (decisions, design, tickets, ADRs, everything) lives under `.wick/`. User: ".scratch is going to be removed everything decisions ADRs everything our skills do goes into .wick". Supersedes Q8 as asked.
- D8: The unified editor is named **Docs**.
- D9: Specs live in one tree `.wick/specs/<slug>/` (`decisions.md`, `design.md`, `issues/<NN>-<slug>.md`); ember stages and Issues move there. ADR location still open (Q14). (changed: under `.wick/docs/`, see D22.)
- D10: Loose Issues (no spec) exist as a top-level list and can be moved into a spec later.
- D11: Every Issue, loose or in a spec, keeps Issue features: status, attachments, fix report, approval.
- D12: docs/guide (and other tracked docs) show in a Docs section and are editable; edits write the tracked file in place.
- D13: One editor: the existing TipTap `IssueEditor` is extended to every document type.
- D14: Git tracks specs and ADRs under `.wick/`; only runtime state stays ignored. (changed: per file, see D20-D21.)
- D15: All 88 ADRs move from `docs/adr/` to `.wick/adr/` in one change (git mv), with every link fixed.
- D16: Only live `.scratch/` folders migrate to `.wick/specs/`; I list them, the User confirms, and the rest is deleted only after the User confirms.
- D17: v1 templates: decisions, design, issue, ADR, guide page.
- D18: A Wick tool creates a document from a template; skills call it.
- D19: Every skill that names `.scratch/`, `docs/adr/` or `.wick/issues/` is changed to the new paths and to the scaffold tool. User: "we need to modify all skills to point to new stuff".
- D20: Git tracking is chosen per file in its frontmatter, and the Docs editor can change it. User: "specify per each file in its front matter if it's tracked or not ... some sensitive stuff that's local, but some big decisions that stay". Applies to every file under the Docs root (Q23). Supersedes Q18; refines D14. Gotcha: git ignores by path, so frontmatter needs a mechanism (Q21), and ignoring a committed file does not remove it from history.
- D21: A new file is tracked by default; `local: true` makes it local.
- D22: Docs root is `.wick/docs/` with `specs/`, `issues/`, `adr/`. (D9, D10, D15 paths move under it.)
- D23: Switching a committed file to local runs `git rm --cached` and warns that history keeps old versions.
- D24: Docs outside `.wick/` shown in Docs: `docs/**`, README.md, GLOSSARY.md, CLAUDE.md, AGENTS.md.
- D25: Docs replaces the Issues tab in the right panel.
- D26: Wick keeps a marked block in `.git/info/exclude` in sync with `local: true` Docs files; rewritten on save, on toggle and on start. Local file names are never committed.
- D27: Wick installs a pre-commit hook that refuses a staged Docs file marked `local: true`.
- D28: Wick runs `git check-ignore` on every tracked Docs file on scaffold, save and start. When an existing ignore rule hides one, the tool result tells the model the rule as `file:line` and the Docs editor shows the same warning. User: "if the project already has gitignores we must somehow warn the model".
- D29: The warning comes with a proposed edit to the ignore file; nothing changes until the User confirms. (A `!` exception fails when a parent folder is ignored, so the proposal may change the original rule.)
- D30: The migration deletes the `issues/` line from `.wick/.gitignore`.

## Non-goals

## Open questions
- None.
