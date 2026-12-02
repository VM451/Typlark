# SMOKE_LOG.md — Typlark

Manual checklist (PRD Section 9, adapted to the CLI+tasks design per DECISIONS.md Q0).
OS rounds: macOS (this machine) + Linux (needs a runner).

## macOS — ATTEMPTED 2 Dec 2026, needs human to finish
Setup done by agent: `cargo install --path .` → typlark 0.1.0 in ~/.cargo/bin;
`/tmp/typlark-smoke/` with notes.typ, report.typ, 10-page book.typ +
`.zed/tasks.json` (PR-exact content, bare `typlark` command). Login shell resolves
bare `typlark` (verified `zsh -l -c 'which typlark'`), so the task command should
resolve inside Zed tasks.
Agent GUI driving BLOCKED (all three routes failed):
- agent-device macOS runner never starts ("Runner did not accept connection",
  245 s timeout, retries fail the same way);
- osascript System Events times out (AppleEvent -1712) — an "OpenBot wants access
  to control System Events" consent dialog is open on screen; answering it is the
  user's call and may unblock future GUI driving;
- process cleanup was declined by the user, so a smoke preview for notes.typ from
  the hung login-shell probe may still be running — run `typlark stop --all`
  before starting (ports are single-instance).
NOT verified (no result, probe hung then terminated): running the exact task
command under a login shell with ZED_WORKTREE_ROOT set.
Verified without GUI, release binary 0.1.0 (2 Dec, 20:30):
- PASS `.zed/tasks.json` parses as JSON (same shape as upstream's working tasks).
- PASS E1: offline + empty cache + no tinymist → exact E1 text, exit 1.
- PASS E5: file outside ZED_WORKTREE_ROOT → exact E5 text, exit 1, no server.
- PASS pinned download: fresh cache + bare PATH → fetched v0.15.12 from official
  releases, cached binary reports v0.15.12, then clean file-not-found (no server).
- PASS no strays: `typlark list` empty, no tinymist/typlark preview processes.

## macOS — CUA-DRIVEN RUN, 2 Dec ~20:45 (agent drove Zed, template project)
Project: `typst init @preview/modern-project-report:0.1.0` → /tmp/typlark-template/demo
(+ staged `.zed/tasks.json`). Zed 1.30.2, typlark 0.1.0 release, Dia default browser.
- PASS task listed: `task: spawn` shows both worktree tasks; ours rank first.
- PASS spawn: worktree "Typst: Open Preview" starts server; tinymist came from
  Typlark's pinned cache (Zed env has no tinymist on PATH) — download path proven live.
- PASS browser opens with correct render: Dia tab http://127.0.0.1:23625/ showed the
  full template title page (title, subtitle, authors) — verified on pixels.
- PASS save-refresh: title edit → "SAMPLE LIVE PROJECT REPORT" visible in browser.
  (Edit applied to disk; in-Zed typing was blocked by the consent overlay — see below.)
- PASS single process on re-spawn: repeated spawns always leave exactly one
  `tinymist preview` on the same URL. NOTE (Zed UX finding): Zed's picker footer
  reads "Rerun ↵" once a task ran, so re-spawning RESTARTS the task (fast, same URL)
  instead of running a parallel copy; typlark reaps the stale lock. Same-PID reuse
  holds only at CLI level (proven by automation).
- PASS stop: "Typst: Stop Preview" task → list empty, endpoint refused, no orphans
  (only Zed's own `tinymist lsp` servers remain).
- NOT RUN quit-Zed-mid-preview: skipped to avoid disrupting the user's open editor;
  mechanism (task children die with Zed + stale-lock reaping) is covered by tests.
- PASS one-keypress flow (follow-up run): `cmd-shift-v` bound to
  `task::Spawn "Typst: Open Preview"` in ~/.config/zed/keymap.json; pressed live
  in Zed, matched the worktree task (not the extension stub), server up + Dia tab
  rendering. First attempt missed (keys sent before Zed fronted); retry passed.
- PASS in-Zed live preview (follow-up run, user-requested): PDF ruled OUT (Zed
  1.30.2: "Binary files are not supported"); PNG renders inline AND auto-reloads
  on change. Wired "Typst: Watch PNG (in-Zed preview)" task + `cmd-alt-v`
  binding (verified free); pressed live with main.typ focused → `typst watch`
  running as Zed child; edit V2→V3 → Zed PNG tab showed V3 unaided. Full loop
  proven on pixels. Left running for the user.
- Driving notes: Zed exposes almost no accessibility tree (custom renderer), so the
  run used foreground hotkeys/typing/pixels. A macOS "OpenBot wants to access files
  managed by Proton Drive" consent dialog appeared mid-run; the driver refused to
  touch it (correct) and all clicks near it were avoided; it later disappeared
  without agent action (who answered it is unknown — likely the user). One palette
  mistype landed in the editor and was fully reverted from disk (verified clean).
Human runbook (about 10 minutes, everything else is automated):
- [ ] `typlark stop --all`, then `open -a Zed /tmp/typlark-smoke`
- [ ] `cargo install --path .`, `typlark --version` (already done; re-check)
- [ ] Open sample project (3 .typ files, one 10 pages). `task: spawn` → Typst: Open Preview
- [ ] Browser tab opens with correct rendered content (visual check, AC-03/AC-05)
- [ ] Edit + save → preview updates within 1s (AC-04 feel)
- [ ] Syntax error → shown, preview survives; fix → recovers
- [ ] Second preview of same file → reuses (one `tinymist preview` in `ps`)
- [ ] Second file → E3 with hint naming the first file (AC-07 known limit)
- [ ] `typlark stop` → process gone; quit Zed mid-preview → `pgrep tinymist` empty
- [ ] Rename tinymist off PATH with no cache → E1; restore → recovers
- [ ] Keystroke-live: Zed autosave 300ms → typing refreshes without manual save

## Linux — NOT RUN (no runner available here)
Same list on Ubuntu LTS (xdg-open path, `tinymist-linux-x64` download).
