"""The parity of the extraction's flattening in Rust (flat.rs) with
extraction.py's `_flat` (proposals/layout_in_rust.md, step 11c-1a): a GDS
flattened by both, without the nets' labels, as the extraction with
resistance reads it, and with them, as the one that names the nets reads
it, with its PDK's pin and fill layers: both written, the same bytes. A
failure of either, the same words or not, is no parity. The aspect runs
it on every block's filled GDS (flat_parity.bzl), the test on fixtures.

Usage:

    flat_parity_program --gds=<path> --pdk=gf180mcuD --out=<report.txt>
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import eda, extraction
from ledare.pdk import pdk as pdk_lib

_PROBE = "_main/ledare/layout/extraction/flat_probe"


def _runfile(path: str) -> str:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return found


def python_flat(gds: Path, workdir: Path, nets: bool, pdk: str) -> bytes | str:
    """`_flat`'s copy of `gds`, as the extraction calls it, or its
    ToolError's words."""
    loaded = pdk_lib.load(pdk)
    fill = extraction._fill_layers(loaded)
    try:
        if nets:
            path = extraction._flat(
                gds,
                workdir,
                nets=True,
                pin_layers=extraction._pin_layers(loaded),
                fill=fill,
            )
        else:
            path = extraction._flat(gds, workdir, nets=False, fill=fill)
    except eda.ToolError as error:
        return f"ToolError: {error}"
    return path.read_bytes()


def rust_flat(gds: Path, workdir: Path, nets: bool, pdk: str) -> bytes | str:
    """The crate's copy of `gds`, or the words of its failure."""
    workdir.mkdir(parents=True, exist_ok=True)
    out = workdir / "flat.gds"
    result = subprocess.run(
        [
            _runfile(_PROBE),
            f"--gds={gds}",
            f"--descriptor={_runfile(f'_main/ledare/pdk/{pdk}.binpb')}",
            f"--nets={'yes' if nets else 'no'}",
            f"--out={out}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return result.stderr.rstrip("\n")
    return out.read_bytes()


def _described(found: bytes | str) -> str:
    if isinstance(found, str):
        return f"failed: {found}"
    return f"wrote {len(found)} bytes"


def compare(gds: Path, pdk: str) -> list[str]:
    """How the two flattenings of `gds` differ, both ways, none where both
    write the same bytes: a failure of either is a difference, though both
    fail in the same words."""
    problems: list[str] = []
    with tempfile.TemporaryDirectory() as work:
        for nets in (False, True):
            way = "with the nets' labels" if nets else "with the pins' labels"
            ours = python_flat(gds, Path(work) / f"py{nets}", nets, pdk)
            theirs = rust_flat(gds, Path(work) / f"rs{nets}", nets, pdk)
            if isinstance(ours, bytes) and ours == theirs:
                continue
            at = ""
            if isinstance(ours, bytes) and isinstance(theirs, bytes):
                first = next(
                    (k for k, (a, b) in enumerate(zip(ours, theirs)) if a != b),
                    min(len(ours), len(theirs)),
                )
                at = f", first at byte {first}"
            problems.append(
                f"{gds} {way}: Python {_described(ours)}; Rust {_described(theirs)}{at}"
            )
    return problems


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gds", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    gds = Path(args.gds).resolve()
    problems = compare(gds, args.pdk)
    if problems:
        sys.stderr.write("".join(f"{p}\n" for p in problems))
        return 1
    Path(args.out).write_text(f"{gds.name}: the same both ways\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
