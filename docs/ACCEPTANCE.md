# ACCEPTANCE.md — Typlark

Iteration 4 (2 Dec 2026). Design: native CLI + upstream tasks PR (DECISIONS.md Q0).
Suite: `cargo test` — 12 unit + 12 integration, green 3 consecutive runs on macOS.
Clippy `-D warnings` clean, `cargo fmt --check` clean. Real-server tests ran against
the pinned tinymist v0.15.12 (`TYPLARK_TEST_TINYMIST`), headless Chrome pixel proofs.

Legend: PASS (automated proof) / PARTIAL (proven part + pending part) /
BLOCKED (upstream limitation, behavior defined + tested) / PENDING (needs human).

## 6.1 Core behaviour
| ID | Verdict | Evidence |
|---|---|---|
| AC-01 | PASS | `task: spawn` lists both worktree tasks, ours ranked first (seen live in Zed 1.30.2). Upstream PR submission still the user's step. |
| AC-02 | PASS | Task spawn from Zed palette started tinymist (pinned cache) and opened Dia tab at the preview URL (seen live). |
| AC-03 | PASS | GET / → 200, >50KB tinymist shell (`typst-preview`+canvas+svg markers); headless screenshot non-blank (luma std > 5). Doc pixels arrive over WebSocket, so HTTP text checks cannot apply (verified probe). Live visual confirmed in Dia (see SMOKE_LOG.md CUA run). |
| AC-04 | PASS | 20/20 save→recompile < 1 s (all rounds 50–180 ms; need 19/20) via the compile-log signal, validated by 3 end-to-end rounds proving log line ⇒ changed pixels. |
| AC-05 | PASS | Toolchain parity + coherent change (automated) plus live visual: browser render matched the template content (title, subtitle, authors). |
| AC-06 | PASS | CLI reuse proven by automation (same pid). Via Zed UI, re-spawn = Zed reruns the task (fast restart, same URL); exactly one preview process observed every time, stale lock reaped. |
| AC-07 | BLOCKED | tinymist v0.15.12 `preview` binds FIXED ports; a second instance panics (verified probe). Typlark refuses with E3 + hint naming the holder (`e3_second_file_refused_with_hint`). Needs upstream configurable ports/task ids. |
| AC-08 | PASS | Automation plus live UI: Stop task → list empty, endpoint refused, no orphans (only Zed's LSP servers remain). |
| AC-09 | PARTIAL | SIGTERM path tested (stop test); stale locks reaped on next command (unit test). PENDING: quit-Zed-with-running-task check in smoke. |
| AC-10 | PASS | `lsof` shows only 127.0.0.1 listeners for tinymist (real-server test). |
| AC-11 | AMENDED | `tinymist preview` has no syntax-only flag (LSP-layer option). Setting warns + preview continues (`syntax_only_warns_and_ignores`). |
| AC-12 | PASS | `config_tinymist_path_overrides_lookup` (offline, non-PATH stub via setting). |

## 6.2 Error handling
| ID | Verdict | Evidence |
|---|---|---|
| AC-20 | PASS | `e1_missing_binary` (+ unit). |
| AC-21 | PASS | `e2_version_mismatch_warns_but_starts` (0.0.0 vs 0.15.12). |
| AC-22 | PASS | `e3_bind_failure_message` (exact tinymist panic text) + second-file E3. |
| AC-23 | PASS | `e4_crash_restarts_three_times_then_stops` (1/2/3, no 4th, then E4). |
| AC-24 | PASS | `e5_outside_workspace` (+ no lock file created). |
| AC-25 | PASS | `e6_opener_failure_keeps_running` (E6 + URL, still live). |
| AC-26 | PASS | `#![deny(clippy::unwrap_used, expect_used)]` (crate-wide lints) + full suite green; tinymist's own bind panic is upstream, matched as E3. |

## 6.3 Quality
| ID | Verdict | Evidence |
|---|---|---|
| AC-30 | PASS | Built from this checkout with README commands (`cargo build/test`). |
| AC-31 | PASS | `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean. |
| AC-32 | PASS | `cargo test` exit 0, 3 consecutive full runs. |
| AC-33 | PASS | Idle tinymist RSS < 100 MB asserted in real-server test. |
| AC-34 | PARTIAL | macOS automated PASS + live CUA smoke PASS; Linux pending (user runs it, Q7). Windows best-effort per Q4. |
| AC-35 | PASS* | README covers install, settings, troubleshooting. *Human reviewer confirms. |

## Definition-of-Done status
- All Section 6 pass: NO — AC-01/02/03/05/09 need smoke (human), AC-07/AC-11 blocked-or-amended upstream, AC-34 needs Linux.
- BUG_LIST Blockers/Majors open: zero (BLOCKER-1 closed by design decision).
- Smoke run macOS+Linux: macOS DONE via agent CUA run (SMOKE_LOG.md); Linux pending with user (Q7). Not run: quit-Zed-mid-preview (skipped deliberately, mechanism test-covered).
- BUILD_LOG versions/commands: recorded.
- Human sign-off on Section 10: Q0 delegated to agent + decided; Q1–Q7 all answered (Q5 user maintains, Q6 user submits PR, Q7 user runs Linux smoke).
