# Upstream tasks PR draft — for zed-extensions/typst

Target: `languages/typst/tasks.json` in zed-extensions/typst.
Status: DRAFT — human submits (needs their GitHub account).
Context: the stock `Typst: Open Preview` task is broken (Linux-only `xdg-open`
against a hardcoded port with no server). This replaces it with tasks that
drive the `typlark` CLI (this repo), which manages the pinned tinymist preview
server and browser lifecycle. See Typlark docs/DECISIONS.md Q0.

## Proposed `tasks.json`

```json
[
  {
    "label": "Typst: Export File",
    "command": "typst",
    "args": ["compile", "\"$ZED_FILE\""],
    "hide": "on_success"
  },
  {
    "label": "Typst: Watch File",
    "command": "typst",
    "args": ["watch", "\"$ZED_FILE\""],
    "reveal": "never",
    "hide": "always"
  },
  {
    "label": "Typst: Open Preview",
    "command": "typlark",
    "args": ["preview", "\"$ZED_FILE\""],
    "reveal": "never"
  },
  {
    "label": "Typst: Stop Preview",
    "command": "typlark",
    "args": ["stop", "\"$ZED_FILE\""],
    "reveal": "never",
    "hide": "always"
  }
]
```

Notes for the PR body:
- `typlark` must be installed (`cargo install typlark`, or
  `cargo install --git https://github.com/VM451/Typlark`); without it the task
  fails with a clear shell error naming the missing command.
- `$ZED_FILE` is absolute; quoting matches the existing Export/Watch style.
- Preview updates follow saves (tinymist file watcher); recommend Zed autosave
  (~300ms) for keystroke-live behavior.
- One preview at a time (tinymist CLI binds fixed ports); `typlark` reports E3
  with a hint when a second file is attempted.
