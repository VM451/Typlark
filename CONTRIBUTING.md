# Contributing to Typlark

Thanks for helping. Small, focused pull requests beat large ones.

## Ground rules

- Rust stable via rustup. No network access in code paths except the pinned
  tinymist download from its official release.
- Never `unwrap()` or `expect()` on user-controlled or process-output paths —
  clippy denies both crate-wide. Return the error catalogue (`E1`–`E6`) or a
  plain message instead.
- Pinned versions live in `src/constants.rs`. Never use "latest" anywhere.
- Localhost only: the preview server must never bind anything but `127.0.0.1`.
- Before copying code from tinymist, typst-preview, or other projects, read
  its license and record the result in `docs/LICENSE-NOTES.md`.

## Workflow

1. Fork and branch from `main` (this repo ships main-branch-only).
2. For a bug: add a failing test that reproduces it first, then fix.
3. Verify before pushing:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

4. Use [Conventional Commits](https://www.conventionalcommits.org/) with a
   scope, e.g. `fix(preview): reuse running server on second open`.

## Tests

- `cargo test` runs unit + stub-based integration tests (fast, offline).
- `TYPLARK_TEST_TINYMIST=/path/to/tinymist cargo test` adds the real-server
  suite (needs the pinned tinymist; Chrome enables pixel proofs, else skipped).
- New user-visible behavior needs a test that proves it; error text is
  contractual — tests match the catalogue wording.

## Reporting bugs

Include: the command run, the full output (with E-code), OS, `typlark
--version`, and `tinymist --version` if installed separately.
