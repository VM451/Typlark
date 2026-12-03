<p align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="Typlark: one keypress in Zed opens a live-rendered Typst preview">
</p>

# Typlark — live Typst preview for Zed

One install, one keypress: open any `.typ` file in Zed and a browser tab shows
the rendered document, updating live as you save. No terminal steps per use.

<p align="center">
  <img src="./assets/readme/preview.png" width="100%" alt="Rendered Typst report served by Typlark on localhost">
</p>

## What it is

Typlark is a small native launcher. It finds (or fetches the pinned) `tinymist`,
starts `tinymist preview` for your file on `127.0.0.1`, opens your browser, and
manages one preview per file: re-running reuses the running server, `stop` ends
it, and stale locks from crashed runs are reaped automatically.

Why a launcher instead of an extension panel? Zed extensions cannot draw UI of
any kind — no panels, buttons, or views — and Zed itself has no viewer for
Typst output, so an embedded preview is impossible until Zed ships one (tracked
in [zed#51633](https://github.com/zed-industries/zed/discussions/51633) and
[zed#27163](https://github.com/zed-industries/zed/discussions/27163)). Typlark
drives the released tinymist binary instead: the same compiler and preview
server as the VS Code extension.

## Install

Requires macOS or Linux (Windows is best-effort) and Rust via rustup only for
source builds. `tinymist` is optional — Typlark uses yours from `PATH`, or
downloads the pinned release (v0.15.12) into its cache on first use. Nothing
else is ever fetched from the network.

From git (recommended):

```sh
cargo install --git https://github.com/VM451/Typlark
```

From a local checkout:

```sh
git clone https://github.com/VM451/Typlark
cd Typlark
cargo install --path .
```

Verify: `typlark --version` should print `typlark 0.1.1`.

## Zed setup

1. Install the binary so `typlark` is on your login-shell `PATH`
   (check with `zsh -l -c 'which typlark'`).
2. In your Typst project, create `.zed/tasks.json`:

```json
[
  {
    "label": "Typst: Open Preview",
    "command": "typlark",
    "args": ["preview", "$ZED_FILE"],
    "reveal": "never"
  },
  {
    "label": "Typst: Stop Preview",
    "command": "typlark",
    "args": ["stop", "$ZED_FILE"],
    "reveal": "never",
    "hide": "always"
  }
]
```

3. Optional one-keypress trigger in `~/.config/zed/keymap.json`
   (verified free in Zed's default macOS keymap):

```json
[
  {
    "context": "Workspace",
    "bindings": {
      "cmd-shift-v": ["task::Spawn", { "task_name": "Typst: Open Preview" }]
    }
  }
]
```

4. Open a `.typ` file and press `cmd-shift-v` (or run the palette action
   `task: spawn` → `Typst: Open Preview`). A browser tab opens with the
   rendered document; saving the file refreshes it, typically in well under
   a second. For keystroke-live updates, enable Zed autosave (~300 ms).

Project (worktree) tasks take precedence over same-named tasks shipped by the
Typst extension, so the keybinding always hits Typlark's task. `.typ` syntax
support itself still comes from Zed's Typst extension.

## Usage

```sh
typlark preview notes.typ              # start (or reuse) the preview
typlark preview notes.typ --no-open    # print the URL without opening a browser
typlark preview notes.typ --tinymist-path /custom/path/tinymist
typlark list                           # running previews
typlark stop notes.typ                 # stop one preview
typlark stop --all                     # stop all previews
```

## Configuration

Optional file `~/.config/typlark/config.toml` (override path with
`$TYPLARK_CONFIG`):

```toml
[preview]
enabled = true          # false disables the preview command
tinymist_path = ""      # empty = PATH lookup, then pinned download
update_on_save = true   # refresh on save (via tinymist's file watcher)
update_on_type = true   # keystroke-live; requires Zed autosave (see above)
syntax_only = false     # unsupported by `tinymist preview`; warned + ignored
open_browser = true     # open the browser automatically
partial_rendering = true  # render only the visible part (smooth scrolling)
```

Precedence: CLI flag > environment (`TYPLARK_TINYMIST_PATH`, `TYPLARK_OPENER`)
> config file > default. More knobs: `TYPLARK_OFFLINE=1` (never download),
`TYPLARK_VERBOSE_UPSTREAM=1` (pass `--verbose` to tinymist),
`TYPLARK_REGISTRY` / `TYPLARK_CACHE` (path overrides, used by tests).

## How it works

- Resolution: explicit flag → `$TYPLARK_TINYMIST_PATH` → config
  `tinymist_path` → `PATH` → pinned download from the official tinymist
  GitHub release. A non-pin version prints an E2 warning and continues.
- One preview per file, tracked in a lock registry under the temp dir.
  Re-running `preview` for a live file reuses it (and re-opens the browser);
  locks of dead processes are reaped on the next command.
- Typlark opens the browser itself (instead of tinymist's `--open`) so a
  failed opener still prints the URL (E6) while the preview keeps running.
- A crashed server is restarted up to 3 times per invocation, then reported
  (E4). Stopping via `typlark stop` removes the lock first, so the death is
  treated as intentional and never restarted.

## Troubleshooting (error catalogue)

| Code | Meaning | Fix |
|---|---|---|
| E1 | tinymist not found | Install tinymist or set `preview.tinymist_path`; unless offline, Typlark downloads the pinned release automatically |
| E2 | version differs from pin | Warning only; preview continues. Install tinymist v0.15.12 to silence it |
| E3 | port cannot be bound | Another preview (or process) holds tinymist's port; the hint names it — `typlark stop` it first |
| E4 | preview crashed | Auto-restarted 3 times, then stopped; re-run `typlark preview` and check the task output |
| E5 | file outside the Zed project | Open the file inside a Zed project to preview it |
| E6 | browser could not open | Preview still runs; open the printed URL manually |

## Limits

- One preview at a time: tinymist's `preview` server currently binds fixed
  ports, so starting a second file reports E3 with a hint naming the file
  that holds the port. Per-file concurrent previews need upstream tinymist
  support (configurable ports on the `preview` CLI).
- No embedded Zed panel (see above). A PNG-watch workaround was verified
  working and then parked; details in `docs/`.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
TYPLARK_TEST_TINYMIST=/path/to/tinymist cargo test  # include real-server tests
```

Real-server tests drive the pinned tinymist plus headless-Chrome pixel
proofs; they skip gracefully when either is missing. Clippy denies
`unwrap_used`/`expect_used` crate-wide — handle errors, don't unwrap them.

Project layout: `src/` (CLI + supervisor), `tests/` (integration suite),
`scripts/` (benchmark harness), `assets/readme/` (README visuals), `docs/`
(decisions, acceptance evidence, build/smoke logs, upstream PR draft).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Bug reports with the E-code,
the command run, and the task output are the most useful kind.

## License

MIT — see [LICENSE](LICENSE). `tinymist` stays a separate binary under its
own license and is never bundled; see `docs/LICENSE-NOTES.md`.
