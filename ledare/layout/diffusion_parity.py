"""The parity of the diffusions' figures in Rust (extraction/diffusions.rs)
with extraction.py's `_diffusions` (proposals/layout_in_rust.md, step
11c-2): of a layout's flat GDS, as `_flat` writes it, and its transistors'
points, as its extracted netlist's marks give them, each transistor's nrd,
nrs, sa, sb, whether it rests on Ledare's estimate, and what the estimate
adds, the same, each float to its last bit. A failure of either is no
parity. The aspect runs it on every block's extraction
(diffusion_parity.bzl), the test on fixtures.

Usage:

    diffusion_parity_program --extracted=<netlist> --gds=<path> --pdk=<pdk>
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

from ledare.layout import eda, extracted_marks, extraction
from ledare.pdk import pdk as pdk_lib

_PROBE = "_main/ledare/layout/extraction/diffusion_probe"


def _runfile(path: str) -> str:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return found


def written(diffusions: dict[str, extraction._Diffusion]) -> str:
    """Each transistor's figures, a line each, as the probe writes them."""
    return "".join(
        f"{name} {d.nrd!r} {d.nrs!r} {d.sa_nm} {d.sb_nm} {d.estimated} {d.beyond!r}\n"
        for name, d in diffusions.items()
    )


def python_figures(flat: Path, points: list[tuple[str, int, int]], pdk: str) -> str:
    """`_diffusions`' figures of the flat GDS `flat`, or its ToolError's
    words."""
    shapes = extraction._shapes(flat, extraction._diffusion_layers(pdk_lib.load(pdk)))
    try:
        return written(extraction._diffusions(shapes, points))
    except eda.ToolError as error:
        return f"failed: ToolError: {error}"


def rust_figures(
    flat: Path, points: list[tuple[str, int, int]], pdk: str, work: Path
) -> str:
    """The crate's figures, or the words of its failure."""
    listed = work / "points.txt"
    listed.write_text("".join(f"{name} {x} {y}\n" for name, x, y in points))
    out = work / "figures.txt"
    result = subprocess.run(
        [
            _runfile(_PROBE),
            f"--flat={flat}",
            f"--descriptor={_runfile(f'_main/ledare/pdk/{pdk}.binpb')}",
            f"--points={listed}",
            f"--out={out}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return f"failed: {result.stderr.rstrip()}"
    return out.read_text()


def compare(gds: Path, points: list[tuple[str, int, int]], pdk: str) -> list[str]:
    """How the two figures of the layout `gds`'s transistors at `points`
    differ, by transistor, none where both are the same."""
    with tempfile.TemporaryDirectory() as work:
        flat = extraction._flat(
            gds,
            Path(work),
            nets=False,
            fill=extraction._fill_layers(pdk_lib.load(pdk)),
        )
        ours = python_figures(flat, points, pdk)
        theirs = rust_figures(flat, points, pdk, Path(work))
    if ours.startswith("failed") or theirs.startswith("failed"):
        return [f"Python {ours.strip()!r}; Rust {theirs.strip()!r}"]
    a, b = ours.splitlines(), theirs.splitlines()
    problems = [
        f"Python {x!r}; Rust {y!r}" for x, y in zip(a, b, strict=False) if x != y
    ]
    if len(a) != len(b):
        problems.append(f"Python figured {len(a)} transistors, Rust {len(b)}")
    return problems


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    for name in ("extracted", "gds", "pdk", "out"):
        parser.add_argument(f"--{name}", required=True)
    args = parser.parse_args(argv)
    text = Path(args.extracted).read_text()
    points = sorted(
        (name, x, y) for name, (x, y) in extracted_marks.device_points(text).items()
    )
    problems = compare(Path(args.gds).resolve(), points, args.pdk)
    if problems:
        sys.stderr.write("".join(f"{args.extracted}: {p}\n" for p in problems[:20]))
        return 1
    Path(args.out).write_text(f"{len(points)} transistors: the same figures\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
