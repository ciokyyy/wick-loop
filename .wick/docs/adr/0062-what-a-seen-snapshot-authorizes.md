# A seen snapshot authorizes only the lines it numbered

A numbered `read` records the whole range it showed, so `retry_call` can fix a patch tag without forcing a fresh `read`. A plain (`plain: true`) read carries no tag header and records nothing, so it can never authorize an anchored `edit`.

Modules: crates/tools/src/edit.rs, crates/tools/src/read.rs

## Amendment: Python wrappers and structured edits

`tools.read` returns a `FileView`, and `tools.edit` / `FileView.edit` render structured Python ops into the same hashed hashline DSL before calling `edit.rs`; stale-tag rebase and seen-line checks stay in Rust. A tag is `None` for plain reads, dirs, URLs, skills, docs and images, so those views never authorize an anchored edit. A numbered `FileView.edit` uses the tag from its seen header and updates `.tag` from the returned `EditResult`. `retry_call` no longer exists: re-read to obtain a fresh tag.
