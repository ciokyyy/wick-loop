# Docs tracking is per file, synced through .git/info/exclude

Some Docs hold big decisions that must survive a clone, and others hold sensitive local notes. Git tracking is therefore chosen per file, strictly scoped to `.wick/docs/**`: a file under `.wick/docs/**` is tracked by default, `local: true` in its frontmatter makes it local, and the Docs editor tracking toggle is shown and allowed only for `.wick/docs/**` (repo-root docs such as `README.md`, `AGENTS.md`, `CLAUDE.md`, `GLOSSARY.md`, and `docs/**` stay git-tracked only).

`.gitignore` takes only fixed patterns and cannot read frontmatter, and `.gitattributes` cannot ignore. Wick therefore keeps a marked block in `.git/info/exclude` matched to the `local: true` files, and rewrites that block on save, on toggle and on start. That file is never committed, so local file names stay private, and every worktree of the clone shares it (tested with git 2.47.3). Switching a committed file to local runs `git rm --cached` and warns that history keeps old versions. Wick installs a pre-commit hook that refuses any staged Docs file marked `local: true`, for the case where Wick was not running or an agent used plain git.

A Project's own ignore rules can hide a tracked file. For example, `.wick/.gitignore:2` `issues/` matches every `issues/` folder under `.wick/`. Wick runs `git check-ignore` on every tracked Docs file on scaffold, save and start. When a rule hides one, the tool result tells the model the rule as `file:line`, and the editor shows the same warning with a proposed edit to the ignore file. Nothing changes until the User confirms, because a `!` exception fails when a parent folder is ignored, so the fix may have to change the original rule. The migration deletes that `issues/` line.

A `*.local.md` naming rule was rejected because toggling would rename the file and break links. A committed managed `.gitignore` was rejected because it publishes the names of local files.

Modules: crates/api/src/docs.rs, crates/tools/src/project_docs.rs, web/src/lib/components/DocEditor.svelte, .wick/.gitignore
