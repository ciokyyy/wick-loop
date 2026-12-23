# Docs: one Markdown format under .wick/docs/, edited in one editor

Specs, decisions, designs, tickets, Issues, ADRs and guides were spread over `.scratch/` (git-ignored), `.wick/issues/` (git-ignored) and `docs/`. They were read as plain Markdown, and only Issues had a rich editor. Every Markdown document is now written as Markdown with `openui` component blocks, and Wick renders it as rich HTML for humans and agents. This is the format issue 005 chose for Issues. The right-panel Issues tab becomes **Docs**, and the TipTap `IssueEditor` is extended to every document type.

Docs live under `.wick/docs/`: `specs/<slug>/` (`decisions.md`, `design.md`, `issues/<NN>-<slug>.md`), `issues/` for loose Issues, and `adr/`. An ember ticket and an Issue are the same thing. Every Issue keeps status, attachments, fix report and approval, and a loose Issue can move into a spec. Docs also shows `docs/**`, README.md, GLOSSARY.md, CLAUDE.md and AGENTS.md, and edits them in place.

`.scratch/` goes away. All ADRs move from `docs/adr/` to `.wick/docs/adr/` in one `git mv` change, with every link fixed. Only live `.scratch/` folders migrate, and nothing is deleted before the User confirms the list. Every skill that names `.scratch/`, `docs/adr/` or `.wick/issues/` changes to the new paths.

v1 ships five Wick templates: decisions, design, issue, ADR and guide page. A template is a section skeleton plus the components that type allows. A Wick tool creates a document from a template, and skills call that tool. Project templates come later.

Raw HTML as the source was rejected because it gives large diffs and is hard to edit; issue 005 rejected it for the same reason. Keeping Issues and tickets separate was rejected, because the User wants one editor for specs, decisions and Issues.

Modules: crates/api/src/issues.rs, web/src/lib/components/IssuesPanel.svelte, web/src/lib/components/IssueEditor.svelte, web/src/lib/issueEditor/, vendor/ember/, .agents/skills/
