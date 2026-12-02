# LICENSE-NOTES.md — Typlark

Record of license review before (not) reusing third-party code (PRD guardrail).
Rule: no vendored code without an entry here.

## Reviewed, NOT copied
- **zed-extensions/typst** (`src/typst.rs`, `extension.toml`, `languages/*`):
  read for design reference only (Dec 2026). No lines copied into Typlark.
  Its license (repo root LICENSE file) was not needed since nothing was taken.
  If the upstream tasks PR reuses its task labels, that PR inherits that repo's
  license (contribution, not vendoring).
- **tinymist** (Myriad-Dreamin/tinymist): used as an external binary only
  (PATH or official release download). Not forked, not vendored, not linked.
- **Zed source** (zed-industries/zed): read-only API/design audit (WIT files,
  extension_host task loading). Nothing copied.

## Dependencies (crates.io, pulled at build time)
Standard permissive-licensed crates: clap, serde, serde_json, toml, ureq,
ctrlc, libc (unix), assert_cmd, tempfile, predicates (dev). Full license texts
ship with the crates; `cargo license`-style audit before first publish.

## Typlark itself
MIT (see LICENSE). Only Typlark's own code is covered; tinymist stays a
separate binary under its own license and must never be bundled.
