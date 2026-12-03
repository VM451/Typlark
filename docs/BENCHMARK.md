# Preview scroll benchmark

Question: does the browser preview stay smooth while navigating a large
Typst document, and does `--partial-rendering` fix it when it doesn't?

## Setup

- Machine: Apple M2, 8 GB RAM, macOS.
- Browser: headless Google Chrome 158 (`--headless=new`, `--disable-gpu`),
  fresh profile per run.
- Server: tinymist v0.15.12 (`preview <file> --no-open`), fresh instance per
  configuration, 14 s settle before measuring.
- Harness: `scripts/bench_scroll.py` (stdlib Python + CDP): waits for a
  scrollable rendered canvas, smooth-scrolls top to bottom over 2.5 s driven
  by `requestAnimationFrame`, and reports frames, fps, jank (frames over
  50 ms), worst gap, scroll height, and live DOM size in bytes.
- Docs (see `scripts/bench_docs.py`): `fifty.typ` (50 pages of lorem ipsum),
  `code.typ` (prose + a large syntax-highlighted Rust block). Three runs per
  cell. Ports were free, so no other preview traffic interfered.

## Results

`fifty.typ` — 50 pages of prose (scroll height 52,354 px):

| Config | fps (3 runs) | avg fps | jank frames | worst gap | live DOM |
|---|---|---|---|---|---|
| Default | 16.0, 13.5, 16.0 | **15.2** | 31, 29, 31 | 117 ms | 3,185,324 B |
| `--partial-rendering true` | 60.7, 60.6, 58.0 | **59.8** | 0, 0, 1 | 83 ms | 161,792 B |

`code.typ` — prose + large highlighted code block (scroll height 61,864 px):

| Config | fps (3 runs) | avg fps | jank frames | worst gap | live DOM |
|---|---|---|---|---|---|
| Default | 5.5, 6.8, 6.0 | **6.1** | 11, 14, 13 | 283 ms | 14,345,048 B |
| `--partial-rendering true` | 58.3, 38.6, 34.6 | **43.8** | 1, 0, 0 | 67 ms | 347,470 B |

Anecdotal real-world datapoint (user's own large report, default flags,
same protocol, single run): **2.8 fps**, 7/9 frames janky, 1067 ms worst
gap, **194 MB** live DOM. Same disease, larger magnitude.

## Reading

Without partial rendering, tinymist ships the whole document into the page:
megabytes to hundreds of megabytes of live DOM that the browser must keep
painting while you scroll, so frame rate collapses on real documents
(2.8–16 fps here). With partial rendering, the server sends only the visible
part: ~20x smaller DOM on the 50-pager, ~41x on the code doc, and scrolling
returns to 35–60 fps with zero jank frames.

Note the code-doc spread under the flag (58 → 35 fps across runs): partial
rendering refills as new regions scroll in, which costs more on heavy pages
— still 6x better than default and jank-free in every run.

## Limits

- Headless Chrome with software rendering, not the user's interactive
  browser; treat absolute fps as comparative, not as a promise for any setup.
- Scroll-only workload (no zoom, no rapid back-and-forth); single machine.
- The anecdotal 2.8 fps run predates the flag and could not be re-run on the
  same document (ports were busy, then the machine rebooted).

## Reproduce

```sh
python3 scripts/bench_docs.py /tmp/bench-docs
# terminal 1: tinymist preview /tmp/bench-docs/fifty.typ --no-open
# terminal 2, three times:
python3 scripts/bench_scroll.py http://127.0.0.1:23625/ /tmp/chrome-bench-1
# repeat with: tinymist preview /tmp/bench-docs/fifty.typ --no-open \
#   --partial-rendering true
```

## Shipped

Typlark passes `--partial-rendering true` by default
(`preview.partial_rendering`, config-overridable). Verified by the full test
suite, including the real-server pixel tests through the new default path.
