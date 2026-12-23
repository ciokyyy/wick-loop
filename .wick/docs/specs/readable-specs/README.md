---
type: note
---
# Readable Specs (Docs) Build Handoff

Unify specs, loose Issues, ADRs, and repo Docs under `.wick/docs/` with Markdown + `openui` blocks, five templates (`doc_create`), per-file git tracking synced via `.git/info/exclude`, and the right-panel `Docs` editor.

- Decisions: `./decisions.md`
- Design: `./design.md`
- Tickets (in dependency order):
  1. `01-project-docs-domain-and-git-tracking.md` (`tier: top`, blocked_by: `[]`)
  2. `02-docs-api-and-startup-sync.md` (`tier: top`, blocked_by: `[01]`)
  3. `03-doc-create-tool-and-prompts.md` (`tier: mid`, blocked_by: `[01, 02]`)
  4. `04-build-links-per-ticket-folders.md` (`tier: mid`, blocked_by: `[02]`)
  5. `05-web-docs-panel-navigation-and-status.md` (`tier: mid`, blocked_by: `[02, 04]`)
  6. `06-web-doc-editor-templates-and-tracking-ui.md` (`tier: mid`, blocked_by: `[05]`)
  7. `07-adr-and-workspace-docs-migration.md` (`tier: top`, blocked_by: `[03, 04, 06]`)
  8. `08-skills-migration-and-grep-gate.md` (`tier: mid`, blocked_by: `[07]`)
- Check command: `scripts/check`
- Commit mode: `per ticket`

Start: open a new Session at this file and read ember-build.
Rule: decide mechanical choices and log them in `build-log.md`, park a ticket that needs a real decision, and ask the human only when nothing unblocked is left (and confirm the `.scratch/` deletion list with the User in ticket 07 before deleting any `.scratch/` folder).
