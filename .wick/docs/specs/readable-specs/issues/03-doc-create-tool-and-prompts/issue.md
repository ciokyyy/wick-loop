---
status: done
blocked_by: [01, 02]
starting_point: fa765c8be55ab90e6fa0fe4d5f52517c639dfa4c
review: pass
check: pass
commit: 9a54449a78c541924120f75d1a9b538678b050b3
docs: docs/guide/docs.md
tier: mid
---
# 03: doc_create bridge tool and prompt updates

- Design: ../design.md, sections "Technical plan > 3. Five built-in templates and doc_create tool"
- Decisions: ../decisions.md D2, D5, D17, D18, D28

## What to build
Add the `doc_create` bridge tool so authorized agents (`Elephant`, `Reviewer`, `Worker`; denied for `Scout` and `Goldfish`) scaffold Docs from the five built-in templates inside `execute`:

```python
doc_create(template, slug, title=None, spec=None, local=False) -> DocCreateResult
# data_fields: path, tag, template, local, warnings
```

`doc_create` writes the template skeleton under `.wick/docs/` without overwriting existing files, records the snapshot in `seen()` for subsequent `edit`, syncs `.git/info/exclude` when `local=True`, runs `git check-ignore -v --no-index -z` when `local=False`, and returns any matching `<ignore_file>:<line> <pattern>` in `warnings` and tool output. Update prompt policy and OpenUI documentation for Docs templates.

## Acceptance criteria
- [x] `cargo test -p wick-core` passes, including `python_signatures_and_returns_match_the_catalogue_table` (`ALL` length `21`, `bridge().count() == 14`, `WRITERS` roles).
- [x] `cargo test -p prompts` passes, verifying `tool.doc_create.description`, `policy.md`, `openui.md`, and identifier allowlists (`backticked_identifiers_in_model_text_name_a_real_tool_or_argument`).
- [x] `cargo test -p tools` passes, including `python_wrappers_expose_every_bridge_data_field` (`fields-ok 14`), `contract` tests confirming `Scout` and `Goldfish` denial, and `doc_create` tests covering all 5 templates, overwrite refusal, `local=True` exclude sync, and `git check-ignore` warning format `file:line`.
- [x] `docs/guide/docs.md` includes the `doc_create` usage and template reference.
- [x] Boundary: `scripts/check-comments` passes (`crates/tools/src/doc_create.rs` budgeted in `scripts/comment-budget.tsv`), `cargo clippy --workspace --all-targets -- -D warnings` passes, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- Updating `build.rs` paths (ticket 04), Web Docs UI (tickets 05-06), or skill file path rewrites (ticket 08).
