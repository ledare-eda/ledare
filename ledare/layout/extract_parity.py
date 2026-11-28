"""The parity of the extraction's program in Rust (extraction/extract_main.rs)
with extraction.py's, which the layout's extraction action runs
(proposals/layout_in_rust.md, steps 11c-1b and 11c-2): the layout extracted
by the Rust, the same text as the action's netlist, each transistor's
diffusion and the marks among it. A failure of the Rust's is no parity. The
aspect runs it on every block's extraction (extract_parity.bzl).

Usage:

    extract_parity_program --extracted=<the action's netlist> --gds=<path>
        --cells=<path> --circuit=<path> --pdk=<pdk> --magic=<path>
        --out=<report.txt>
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

_PROGRAM = "_main/ledare/layout/extraction/extract_program"


def rust_extract(
    gds: Path, cells: Path, circuit: Path, pdk: str, magic: Path, work: Path
) -> str | bytes:
    """The Rust's netlist of the layout, its text, or the bytes of what it
    printed where it failed."""
    files = runfiles.Create()
    program = files.Rlocation(_PROGRAM) if files is not None else None
    if program is None:
        raise FileNotFoundError(f"{_PROGRAM} is not in the runfiles")
    out = work / "extracted.spice"
    result = subprocess.run(
        [
            program,
            f"--gds={gds}",
            f"--cells={cells}",
            f"--circuit={circuit}",
            f"--pdk={pdk}",
            f"--magic={magic}",
            f"--out={out}",
        ],
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        return result.stderr
    return out.read_text()


def compare(extracted: str, theirs: str | bytes) -> list[str]:
    """How the Rust's netlist differs from the Python's, `extracted`: none
    where they are the same text."""
    if isinstance(theirs, bytes):
        return [f"Rust failed: {theirs.decode(errors='replace')}"]
    if extracted == theirs:
        return []
    a, b = extracted.split("\n"), theirs.split("\n")
    line = next(
        (k for k, (x, y) in enumerate(zip(a, b, strict=False)) if x != y),
        min(len(a), len(b)),
    )
    shown = (
        f"Python: {a[line]!r}" if line < len(a) else "Python: (ended)",
        f"Rust: {b[line]!r}" if line < len(b) else "Rust: (ended)",
    )
    return [
        f"the netlists differ first at line {line + 1} of {len(a)} and {len(b)}: "
        + "; ".join(shown)
    ]


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    for name in ("extracted", "gds", "cells", "circuit", "pdk", "magic", "out"):
        parser.add_argument(f"--{name}", required=True)
    args = parser.parse_args(argv)
    extracted = Path(args.extracted).read_text()
    with tempfile.TemporaryDirectory() as work:
        theirs = rust_extract(
            Path(args.gds),
            Path(args.cells),
            Path(args.circuit),
            args.pdk,
            Path(args.magic).absolute(),
            Path(work),
        )
    problems = compare(extracted, theirs)
    if problems:
        sys.stderr.write("".join(f"{args.extracted}: {p}\n" for p in problems))
        return 1
    Path(args.out).write_text(f"{Path(args.extracted).name}: the same text\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
