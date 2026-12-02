# DECISIONS.md — Typlark (PRD Section 10)

Status legend: PENDING = awaiting human, DECIDED = signed off.

## Q0 (NEW, blocks all build work): How to proceed given the Zed API finding?
**Finding:** the current Zed extension API (0.7.0, latest; WIT audited to since_v0.8.0)
cannot spawn background processes, register palette commands, or open URLs (see BUILD_LOG.md).
PRD Section 5.1 as written is not implementable today.
**Options put to human 2 Dec 2026:**
- (a) Tasks-based Typlark extension: ship `tasks.json` + docs that run
  `tinymist preview $ZED_FILE --open`; Zed runs it as a task (stop/reveal built in).
  Violates PRD 5.1's "do not substitute shell tasks" — needs PRD amendment.
- (b) Contribute to WeetHet typst extension instead: fix its broken Open Preview stub,
  add preview tasks for macOS+Linux, pin-aware docs. Smallest useful change; no new listing.
- (c) Pause extension work; track Zed #51633/#27163 until a preview/command API exists.
**Further finding (2 Dec 2026):** extension tasks load only from the language-owning
extension's own `languages/<name>/tasks.json` (extension_host.rs:2388). A separate
`typlark` extension cannot attach tasks to Typst; duplicating the language would conflict
with the installed Typst extension and violate PRD "do not re-implement LSP features".
Upstream zed-extensions/typst is alive (latest commit Aug 2026) with an open
"live Typst preview inside Zed" issue.
**DECISION (by agent, human-delegated 2 Dec 2026): hybrid.**
- Typlark ships as a native Rust CLI: pin-aware `tinymist preview` launcher with
  one-per-file lifecycle, reuse, stop, and error catalogue E1–E6. Shipped via
  cargo/Homebrew under the Typlark name (clearance still required, 12.1).
- Zed integration = PR to zed-extensions/typst replacing its broken preview stub with
  tasks calling `typlark preview $ZED_FILE`. One install (CLI) + automatic extension
  update = no per-use terminal steps. PR content drafted in `zed-tasks/`; human submits.
**PRD amendments (same delegation):**
- 5.1: "Rust CLI + upstream tasks" replaces "WASM extension spawns processes".
- 5.6: ship CLI (crates.io) + upstream PR replaces Zed-registry listing. Registry
  submission revives only if Zed gains a command/process API.
- AC-01: command surfaces as `task: spawn` -> `Typst: Open Preview` (palette-adjacent).
- AC-09: best-effort via child-process semantics (SIGTERM kills child; SIGKILL orphans
  reaped on next run via stale-lock PID check + `typlark stop --all`).
- AC-11 (syntax-only): at risk — `tinymist preview` has no syntax-only CLI flag in
  v0.15.12 (it is an LSP-layer option). Verify during build; report honestly if unmappable.
- update_on_type: keystroke-live follows Zed autosave + tinymist's file watcher; the CLI
  adds no debounce of its own in v1 (documented in README).
**Status:** DECIDED.

## Q1: Separate extension or contribute to WeetHet typst?
**Status:** DECIDED (via Q0): neither pure form. Typlark = native CLI (own product,
own name) + tasks PR to zed-extensions/typst. No separate Zed extension listing.

## Q2: Display name / ID
PRD-decided: Typlark / `typlark` / Typlark. **Status:** DECIDED (per PRD; clearance still pending, see 12.1).

## Q3: Keystroke updates by default?
Human chose 2 Dec 2026: ON. Honest limitation: the CLI launches `tinymist preview`,
which watches the saved file; keystroke-live therefore requires Zed autosave enabled.
README documents the autosave setting; CLI adds no debounce of its own in v1.
**Status:** DECIDED.

## Q4: Windows in MVP?
Human chose 2 Dec 2026: no (best-effort only). AC-34 covers macOS+Linux.
**Status:** DECIDED.

## Q5: Maintainer after release?
Human chose 2 Dec 2026: the user maintains Typlark (agent assists on request).
**Status:** DECIDED.

## Q6: Upstream PR submission?
Human chose 2 Dec 2026: the user submits the PR to zed-extensions/typst from
`zed-tasks/PR_DRAFT.md`.
**Status:** DECIDED.

## Q7: Linux smoke coverage?
Human chose 2 Dec 2026: the user runs the SMOKE_LOG.md checklist on Ubuntu.
Agent has no Linux runner. Asset assumption to confirm there: `tinymist-linux-x64`.
**Status:** DECIDED.

## Follow-up (2 Dec 2026): in-Zed preview, user-requested
User wants the render visible INSIDE Zed, not only in a browser. Verified live:
a true embedded panel is impossible (no Zed UI/webview API; PDF unsupported in
Zed 1.30.2), but PNG-watch + Zed's auto-reloading image viewer delivers a live
in-Zed preview today. Shipped as task + `cmd-alt-v` binding (README documents
it). Browser flow stays for the full experience (all pages, one view).
User verdict same day: PNG flow is not the product they want; a VS Code-style
embedded panel needs Zed core changes (no extension/UI API exists — verified).
DECIDED: drop in-Zed pursuit for now, browser flow is the product. Watch task
stopped, probe PNGs removed; task + binding left in place, parked.
