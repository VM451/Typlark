# ITERATION_LOG.md — Typlark

## Iteration 1 (2 Dec 2026)
Plan: verify Section 4 environment; read WeetHet source; confirm tinymist preview flags;
  target: unblock AC-01..AC-12 scoping. Verify by: recorded command output.
Change: none (research only — no code until direction is decided).
Result: env PASS (pinned tinymist v0.15.12, api 0.7.0, Zed 1.30.2, wasm32-wasip2);
  reference read; preview probe PASS (localhost-only, 200 + SVG page).
  BLOCKER-1 found: Zed WASM API has no background-spawn/command-palette/URL capability
  (full WIT grep). Wrote BUILD_LOG.md, DECISIONS.md, BUG_LIST.md, ACCEPTANCE.md.
  Asked human for direction (Q0). Regression: n/a (no code yet).

## Iteration 2 (2 Dec 2026)
Plan: resolve Q0 (human delegated the decision); scaffold the decided design.
  Verify by: decision recorded with evidence; crate builds.
Change: audited extension task loading (tasks load only from the language-owning
  extension) + upstream activity (alive, open preview issue). Decided hybrid:
  native Typlark CLI + tasks PR to zed-extensions/typst; amended PRD 5.1/5.6,
  AC-01/09/11. Scaffolded CLI (resolve/preview/stop/list, registry, E1–E6).
Result: builds; clippy clean. Probed dual-preview: tinymist CLI uses FIXED ports,
  second instance panics → AC-07 blocked upstream; single-instance guard (E3+hint).
  Regression: n/a (no tests yet).

## Iteration 3 (2 Dec 2026)
Plan: integration suite (stub + real server) targeting AC-03/04/06/08/10/12/20–26/33.
  Verify by: `cargo test` green.
Change: 11 integration tests (fake-tinymist stub, real-server test with HTTP checks).
Result: 7 pass, 4 fail. Fail causes found: (a) E3 matcher missed tinymist's exact
  "Address already in use" wording; (b) E4/E5 texts broke PRD sentences (colon
  replaced the contractual period); (c) supervisor re-stored the lock every loop,
  resurrecting it after `stop` (→ crash-restart + orphaned processes, cleaned up);
  (d) preview page is a static shell — doc text arrives over WebSocket, so HTTP
  text checks cannot work (AC-03/04/05 checks redesigned, see it.4).
  Regression: stub suite 10/10 after fixes (a–c).

## Iteration 4 (2 Dec 2026)
Plan: real end-to-end proofs without HTTP text: verbose compile-log signal
  (TYPLARK_VERBOSE_UPSTREAM) + headless-Chrome screenshots + image-crate pixel
  analysis. Verify by: full suite green twice + no orphans.
Change: `--verbose` passthrough env; warmup-until-nonblank; 3 e2e log⇒pixel
  coupling rounds; 20 fast log rounds; toolchain-parity + coherent-change AC-05;
  pid_t overflow guard + stale-lock reap test; README/LICENSE/LICENSE-NOTES/
  zed-tasks PR draft/SMOKE_LOG.
Result: FULL SUITE GREEN 3 consecutive runs (12 unit + 12 integration), clippy
  + fmt clean, no orphans. AC-04: 20/20 rounds 50–180 ms. ACCEPTANCE.md updated:
  19 PASS, 4 PARTIAL (need smoke/Linux/human), 1 BLOCKED (AC-07), 1 AMENDED (AC-11).
