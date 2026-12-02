# BUG_LIST.md — Typlark

Severity: Blocker > Major > Minor. Status: Open / Fixed / Wontfix (+ reason).

## Open
- **MINOR-1 (Minor, Open):** Reference typst extension's `Typst: Open Preview` task is broken
  (xdg-open + hardcoded port). Fix via the planned upstream tasks PR (DECISIONS.md Q0).

## Closed
- **BLOCKER-1 (Blocker, Closed 2 Dec 2026):** PRD Section 5.1 unimplementable on current Zed API.
  No WASM host function spawns background processes or opens URLs; only blocking
  `run-command` exists. `tinymist preview` never exits, so it cannot run through it.
  Evidence: BUILD_LOG.md "Zed extension API audit".
  Resolution: hybrid direction decided (DECISIONS.md Q0, human-delegated). PRD amended.
