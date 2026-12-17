# AGENTS.md — crates/wick

## Purpose

Tiny leaf binary crate that produces the `wick` executable. It embeds `web/build` via `rust-embed`, stamps `WICK_BUILD_VERSION` in `build.rs`, initializes stderr tracing, and calls `wick_daemon::run_cli`; daemon logic lives in `crates/daemon`.

## Layout

- `build.rs` — reads `WICK_BUILD_VERSION` (fallback `CARGO_PKG_VERSION`) and emits `cargo:rustc-env`.
- `src/main.rs` — `Assets` embed, `embedded_asset`, `parse_cli(VERSION)` and `run_cli`, so `wick --version` prints the release version.
- `tests/` — CLI and end-to-end tests: `mcp_stdout.rs`, `skills_live.rs`, `update_check.rs` (also checks `wick --version`), `web_bundle.rs`.

## Notes

- `crates/daemon` stays a pure library; do not add a binary or `build.rs` there.
- Web UI resolves at request time: explicit `--web-dir` (`WICK_WEB_DIR`) or sibling `<exe_dir>/web`, else this embedded bundle.
