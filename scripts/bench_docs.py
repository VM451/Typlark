#!/usr/bin/env python3
"""Generate the BENCHMARK.md fixture docs (see that file for the protocol).

Usage (from the repo root):
    python3 scripts/bench_docs.py <out-dir>

Creates:
    fifty.typ   50 pages of lorem ipsum (page-count scaling)
    code.typ    one page of prose + a large syntax-highlighted Rust block
                (taken from this repo's own src/preview.rs)
"""
import pathlib
import sys


def main() -> None:
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".")
    out.mkdir(parents=True, exist_ok=True)
    parts = ["= Bench Fifty\n"]
    for i in range(1, 51):
        parts.append(f"\n== Section {i}\n\n#lorem(180)\n")
        parts.append("\n#pagebreak()\n" if i < 50 else "\n")
    (out / "fifty.typ").write_text("".join(parts))
    code = (
        pathlib.Path(__file__).resolve().parent.parent
        / "src"
        / "preview.rs"
    ).read_text()
    (out / "code.typ").write_text(
        "= Code Review\n\n#lorem(40)\n\n```rust\n" + code * 6 + "\n```\n"
    )
    print("wrote fifty.typ + code.typ to", out)


if __name__ == "__main__":
    main()
