"""The parity of the extraction's program in Rust (extraction/extract_main.rs)
with extraction.py's, which the layout's extraction action runs
(proposals/layout_in_rust.md, step 11c-1b): the layout extracted by the
Rust, the same text as the action's netlist but each transistor's
diffusion, which the Rust adds at step 11c-2, taken out of the Python's: the
nrd, nrs, sa and sb that end each transistor's card, and the mark of how
many of them rest on Ledare's estimate. A failure of the Rust's is no
parity. The aspect runs it on every block's extraction
(extract_parity.bzl).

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

from ledare.pdk import pdk as pdk_lib

_PROGRAM = "_main/ledare/layout/extraction/extract_program"

# The mark of the estimated squares (extracted_marks.py's
# `ESTIMATED_SQUARES`), which the Rust writes at step 11c-2.
_ESTIMATED_SQUARES = "* ledare: estimated squares "

# The words that end a transistor's card, its diffusion's, in their order.
_DIFFUSION = ("nrd=", "nrs=", "sa=", "sb=")


def mosfet_cells(pdk: str) -> frozenset[str]:
    """The cells of the PDK's MOSFETs, whose cards end in their diffusion,
    as the extraction's readers know them (readers.rs's `device_cells`)."""
    classes = pdk_lib.load(pdk).descriptor.device_classes
    return frozenset(
        cell for c in classes for cell in (c.nmos.cell, c.pmos.cell) if cell
    )


def without_diffusions(text: str, mosfets: frozenset[str]) -> str:
    """`text`, an extracted netlist, without each transistor's diffusion:
    the four words that end its card's words, before its end comment, of a
    transistor's card, an X or an M card of a cell of `mosfets`, and the
    estimated squares' mark; a comment line, and another card, kept whole."""
    lines = []
    for line in text.split("\n"):
        if line.startswith(_ESTIMATED_SQUARES):
            continue
        body, semicolon, comment = line.partition(" ;")
        words = body.split(" ")
        cell = next((w for w in reversed(words) if "=" not in w), "")
        if (
            line[:1] in ("X", "M")
            and cell in mosfets
            and len(words) > 4
            and all(
                word.startswith(prefix)
                for word, prefix in zip(words[-4:], _DIFFUSION, strict=True)
            )
        ):
            line = " ".join(words[:-4]) + semicolon + comment
        lines.append(line)
    return "\n".join(lines)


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


def compare(extracted: str, theirs: str | bytes, mosfets: frozenset[str]) -> list[str]:
    """How the Rust's netlist differs from the Python's, `extracted`, its
    transistors' diffusions taken out, of the cells `mosfets`: none where
    they are the same text."""
    if isinstance(theirs, bytes):
        return [f"Rust failed: {theirs.decode(errors='replace')}"]
    ours = without_diffusions(extracted, mosfets)
    if ours == theirs:
        return []
    a, b = ours.split("\n"), theirs.split("\n")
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
    problems = compare(extracted, theirs, mosfet_cells(args.pdk))
    if problems:
        sys.stderr.write("".join(f"{args.extracted}: {p}\n" for p in problems))
        return 1
    Path(args.out).write_text(
        f"{Path(args.extracted).name}: the same but its diffusions\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
