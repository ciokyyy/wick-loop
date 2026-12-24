# Rust Release Practices

Use `mitts` for everything local: building (`mitts build`), testing
(`mitts test`), formatting (`mitts fmt`), linting (`mitts clippy`), checking
(`mitts check`), running (`mitts run`), benchmarks (`mitts bench`),
documentation (`mitts doc`), and coverage (`mitts coverage` / `mitts llvm-cov`).

Why mitts, not cargo, on this host: mitts (`~/.cargo/bin/mitts`) uses a
shared artifact cache (CAS) and an isolated target per workspace instead of
one ever-growing workspace `target/`. That is a disk-space, RAM and speed
win: the shared cache deduplicates artifacts across workspaces (a cargo
`target/` observed at 51GB filled this VPS's disk and swap-thrashed it),
warm rebuilds restore from cache instead of recompiling, and `mitts gc`
prunes the cache under quotas (`--max-bytes`, `--max-age-secs`). Bare cargo
only where mitts has no equivalent (see the fallback list below).

Verified against `mitts --help` on this host:

- Native mitts commands: `build`, `check`, `test`, `clippy`, `fmt`, `run`,
  `bench`, `doc`, `rustdoc`, `coverage`, `llvm-cov`, `gc`, `clean`, `tree`,
  `update`, `metadata`, `package`, `publish`.
- `mitts machete` dispatches to cargo-machete and works. `mitts deny` and
  `mitts nextest` also dispatch to their plugins but are broken on mitts
  0.5.9: deny gets empty `cargo metadata` JSON, nextest rejects the mitts
  metadata shape. Use `cargo deny` / `cargo nextest` until mitts is fixed.
- No mitts equivalent: `audit` (`mitts audit` answers "no such command").
  Fallback: `cargo audit` where installed, or `cargo deny check advisories`,
  which covers the same advisory database. Release tooling likewise has no
  mitts form in `mitts --help`: `cargo release` (version bumps/tags) and
  cargo-dist (binary distribution below) stay cargo plugin invocations.

## Toolchain and edition

- Prefer the latest stable compiler and the latest edition for new code.
- If older-compiler support matters, declare it explicitly with
  `package.rust-version` in `Cargo.toml` and test that version in CI.

## Crate-level lints

Add these to `lib.rs`/`main.rs` before release:

```rust
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]
```

- `forbid(unsafe_code)` prevents direct `unsafe` (transitive uses through
  dependencies are still allowed). Omit only for crates that genuinely need
  `unsafe`, and isolate those blocks with `// SAFETY:` comments.
- `deny(missing_docs)` fails the build when a public API lacks a rustdoc
  comment.
- Optionally forbid explicit panics in library code with
  `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` — but
  note panics are often appropriate; apply this only where callers need
  `Result`-based error handling throughout.

## Supply-chain checks

- [`cargo audit`](https://github.com/rustsec/rustsec) (no mitts equivalent; fallback `cargo deny check advisories`) in CI flags
  dependencies with known advisories.
- [`cargo deny`](https://github.com/EmbarkStudios/cargo-deny) (mitts dispatch broken on 0.5.9, see above) additionally
  enforces license and source policies on the dependency tree — useful for
  catching a copyleft dependency slipping into a permissively licensed
  project.

## Publishing to crates.io

- Use crates.io [trusted publishing](https://crates.io/docs/trusted-publishing)
  (OIDC from GitHub Actions) instead of long-lived API tokens.
- [`cargo release`](https://github.com/crate-ci/cargo-release) manages
  version bumps, tagging, and pushing. A common configuration in
  `Cargo.toml`, with the actual publish performed by CI:

```toml
[package.metadata.release]
publish = false # handled by GitHub Actions
push = true
```

- Set `license` (SPDX expression), `description`, `repository`, and
  `documentation` in `Cargo.toml`; crates.io and docs.rs surface these
  directly. docs.rs builds documentation automatically on publish.

## Binary distribution

For tools with end-user binaries, use
[cargo-dist](https://github.com/axodotdev/cargo-dist) or
[goreleaser](https://goreleaser.com/) to build multi-platform release
artifacts and installers from CI on each tag.
