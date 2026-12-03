# BUILD_LOG.md — Typlark

## Pinned versions (single source of truth)
- tinymist: **v0.15.12** (latest stable, 2 Dec 2026). Commit 9681433b09c3ae15b9794a42a399fecec0aa0747. Bundled Typst 0.15.1.
- zed_extension_api: **0.7.0** (latest on crates.io, 2 Dec 2026).
- Zed under test: **1.30.2** (macOS, /Applications/Zed.app).
- WASM target: **wasm32-wasip2** (per current Zed docs; installed via rustup).
- Rust: stable 1.99.1 via rustup (aarch64-apple-darwin).

## Section 4 environment verification (2 Dec 2026)
| Item | Result |
|---|---|
| Rust via rustup | PASS: stable-aarch64-apple-darwin, rustc 1.99.1 |
| wasm32-wasip2 target | PASS after manual install (`rustup target add wasm32-wasip2`) |
| Zed + dev-extension workflow | PASS: Zed 1.30.2 at /Applications/Zed.app; `zed: install dev extension` available |
| tinymist binary | PASS after pin install: v0.15.12 from official GitHub release (`tinymist-darwin-arm64`), verified `--version` |
| typst (cross-check) | PASS: typst 0.15.1 via Homebrew (matches tinymist's bundled Typst 0.15.1) |
| zed_extension_api compat | PASS: 0.7.0 is latest; reference typst extension (0.2.2) builds against it |

## tinymist preview flags (pinned v0.15.12, from `preview --help`)
Full command surface: `tinymist preview [OPTIONS] [INPUT]`.
- No `--port` flag. No `--data-plane-host` flag in this version (`--host` is deprecated).
- `--open` / `--no-open`: opens preview in browser after compile (`--no-open` wins if both).
- `--format paged|html|bundle` (default paged), `--preview-mode document|slide`.
- `--root, --font-path, --ignore-system-fonts, --package-path, --package-cache-path, --cert`.
- Verified runtime behavior (probe 2 Dec 2026): binds **127.0.0.1 only**
  (data plane :23625, control plane :23626, self-assigned), watches files itself,
  `GET /` on data plane returns 200 with ~2MB rendered SVG page. AC-10 holds by tinymist default.
- Conclusion: `tinymist preview "$FILE" --open` alone delivers start + localhost serve + browser + live reload.

## Reference extension read (zed-extensions/typst @ main, 2 Dec 2026)
- `src/typst.rs` (188 lines): only LSP wiring. PATH lookup, else downloads **latest**
  tinymist release (unpinned — Typlark must not copy this pattern), asset
  `tinymist-{darwin,linux,win32}-{arm64,x64,x86}`.
- `languages/typst/tasks.json` ships a broken `Typst: Open Preview` stub:
  `xdg-open http://127.0.0.1:23635/` (Linux-only opener, hardcoded port, no server).
- No preview logic to reuse; grammar/config/brackets reusable under its license (see LICENSE-NOTES.md).

## Zed extension API audit (BLOCKER, 2 Dec 2026)
Audited `zed_extension_api` 0.7.0 guest trait + full WIT tree (`since_v0.0.1`..`since_v0.8.0`,
sparse clone of zed-industries/zed @ main):
- Extension trait exports only: language-server-context/DAP/slash-command/docs hooks.
- Only process host function: `run-command` — "executes the given command as a child
  process, **waiting for it to finish** and collecting all of its output." No detach,
  background spawn, kill, PID handles, open-URL, or palette-command registration anywhere
  in any WIT version (grep verified).
- Consequence: PRD Section 5.1 as written (Rust code spawns/manages `tinymist preview`,
  registers a palette command, opens the browser, tracks PIDs) is **not implementable**
  against the current Zed API. `tinymist preview` never exits, so `run-command` would block forever.
- Filed as BLOCKER-1 in BUG_LIST.md. Direction decision requested from human (DECISIONS.md).

## Commands used
```
rustup show; rustc --version; rustup target add wasm32-wasip2
rustup component add rustfmt clippy
curl -sL -o /tmp/tinymist-pin/tinymist https://github.com/Myriad-Dreamin/tinymist/releases/download/v0.15.12/tinymist-darwin-arm64
/tmp/tinymist-pin/tinymist --version; /tmp/tinymist-pin/tinymist preview --help
git clone --depth 1 https://github.com/zed-extensions/typst /tmp/zed-typst-ref
cargo search zed_extension_api; defaults read /Applications/Zed.app/Contents/Info.plist CFBundleShortVersionString
cargo fmt; cargo clippy --all-targets -- -D warnings; cargo test
TYPLARK_TEST_TINYMIST=/tmp/tinymist-pin/tinymist cargo test  # with real-server + pixel proofs
```

## Key probes (all 2 Dec 2026, tinymist v0.15.12, macOS)
- Preview binds 127.0.0.1:23625 (data) + :23626 (control), self-assigned; no
  port flags exist. `GET /` → 200, ~2 MB.
- Second `preview` instance panics: `AddrInUse, "Address already in use"`
  (http.rs:37 unwrap) → AC-07 blocked upstream; ports are FIXED.
- Served page is a static shell (typst-preview WASM + canvas); document pixels
  arrive over WebSocket — no doc text in HTTP body (AC-03/04/05 checks adapted).
- `--verbose` prints `... compilation succeeded in Nµs` per save → AC-04 signal.
- Headless Chrome real-time screenshot captures rendered pixels once warm
  (4.7 KB blank cold → 118 KB rendered); `--virtual-time-budget` freezes too
  early and must NOT be used.

## Perf probe (3 Dec 2026): scroll smoothness
Symptom: laggy navigation in the browser preview on a large document.
Measured headless-Chrome scroll FPS over a full top-to-bottom pass:
- Default flags on a real-world doc: 2.8 fps, 7/9 frames over 50 ms, 194 MB page DOM.
- Same protocol on a 7-page image-heavy synthetic doc: 60.4 fps either way,
  but `--partial-rendering true` cut the live DOM from 4.5 MB to 76 KB (~58x).
Root cause: without partial rendering tinymist ships the whole document to the
page; huge DOMs tank frame rate. Fix: pass `--partial-rendering true` by
default (`preview.partial_rendering`, config-overridable). Verified by the full
test suite incl. the real-server pixel tests through the new default path.

## Scroll benchmark (3 Dec 2026): full protocol in docs/BENCHMARK.md
Headless-Chrome scroll FPS, fresh server per config, 3 runs each: fifty.typ
default 13.5–16 fps vs partial 58–60.7 fps (DOM 3.2 MB → 162 KB); code.typ
default 5.5–6.8 fps vs partial 34.6–58.3 fps (DOM 14.3 MB → 347 KB).
Shipped as the default (`preview.partial_rendering`, config-overridable).
