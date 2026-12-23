# Issue tracker: Local Markdown

Issues and specs for this repo live as markdown files in `.wick/docs/`.

## Conventions

- One feature per directory: `.wick/docs/specs/<feature-slug>/`
- Feature docs live at `.wick/docs/specs/<feature-slug>/decisions.md` and `design.md` (create with `doc_create`)
- Implementation issues are one folder per ticket at `.wick/docs/specs/<feature-slug>/issues/<NN>-<slug>/issue.md`, numbered from `01`, never a single combined tickets file; loose issues live under `.wick/docs/issues/<NNN>-<slug>/issue.md`
- Triage state is recorded in leading YAML frontmatter (`status: open | in-progress | blocked | done` and optional `resolution: fixed | accepted | parked`; see `triage-labels.md` for triage workflow)
- Comments and conversation history append to the bottom of the file under a `## Comments` heading

## When a skill says "publish to the issue tracker"

Create or scaffold the Doc under `.wick/docs/specs/<feature-slug>/` or `.wick/docs/issues/` with `doc_create` when available (or create the directory and file if needed).

## When a skill says "fetch the relevant ticket"

Read the file at the referenced path. The user will normally pass the path or the issue number directly.

## Wayfinding operations

Used by `/ember-slice`. The **map** is a file with one **child** file per ticket.

- **Map**: `.wick/docs/specs/<effort>/map.md` (the Notes / Decisions-so-far / Fog body).
- **Child ticket**: `.wick/docs/specs/<effort>/issues/NN-<slug>/issue.md`, numbered from `01`, with the question in the body. Leading YAML frontmatter records `type:` (`research`/`prototype`/`grilling`/`task`) and `status:` (`open`/`in-progress`/`blocked`/`done`).
- **Blocking**: `blocked_by: [NN, NN]` in YAML frontmatter. A ticket is unblocked when every file it lists is `done`.
- **Frontier**: scan `.wick/docs/specs/<effort>/issues/` for unblocked tickets with `status: open`; first by number wins.
- **Claim**: set frontmatter `status: in-progress` and save before any work.
- **Resolve**: append the answer under an `## Answer` heading, set frontmatter `status: done`, then append a context pointer (gist + link) to the map's Decisions-so-far in `map.md`.
