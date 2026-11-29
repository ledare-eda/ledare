# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Renders the blocks' measured areas from their committed layout goldens.

    bazel run //blocks:area_table
    bazel run //blocks:area_table -- --output=<path>

prints the table, or writes it to `--output`, a path taken from the
directory that `bazel run` started in; `//blocks:tables` writes it as
`blocks/areas.md` in the directory that it is given, with the blocks'
other tables. It is in no file of the source tree: blocks/README.md's
"Area and power" keeps what is authored, the limits and where they come
from, and the power that each block takes.
"""

from __future__ import annotations

import argparse
import math
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import golden_pb2
from ledare.tables import table_file

_PDKS = ("sky130A", "gf180mcuD")


def areas(golden: golden_pb2.GoldenFile) -> str:
    """The rounded areas, with a dash for an unsupported PDK."""
    found: dict[str, str] = {}
    for entry in golden.entries:
        if entry.name not in _PDKS or entry.name in found:
            raise ValueError(f"unexpected or duplicate golden entry: {entry.name}")
        if not entry.HasField("drawn") or not entry.drawn.HasField("bbox"):
            raise ValueError(f"{entry.name}: no drawn bounding box")
        box = entry.drawn.bbox
        if not all(box.HasField(field) for field in ("x0", "y0", "x1", "y1")):
            raise ValueError(f"{entry.name}: incomplete bounding box")
        width, height = box.x1 - box.x0, box.y1 - box.y0
        area = width * height
        if width <= 0 or height <= 0 or not math.isfinite(area):
            raise ValueError(f"{entry.name}: invalid bounding box")
        found[entry.name] = f"{area:.0f}"
    if not found:
        raise ValueError("golden has no entries")
    return " / ".join(found.get(pdk, "-") for pdk in _PDKS) + " µm²"


def table(goldens: Mapping[str, golden_pb2.GoldenFile], target: str) -> str:
    """The table of each block's areas, in the order of `goldens`, as
    `target` renders it."""
    return "".join(
        [
            f"<!-- Rendered by `bazel run {target}`. -->\n\n",
            "# The blocks' areas\n\n",
            "Each block's cell's bounding box on each PDK, as a spec's "
            "`layout().area` measures it, from its committed layout golden, "
            "rounded to a whole "
            "µm², and a dash where the block has no parameters for the PDK. "
            'blocks/README.md, "Area and power", gives each block\'s limits '
            "and where they come from.\n\n",
            f"| Block | Area, {' / '.join(_PDKS)} |\n",
            "|---|---|\n",
            *(f"| {block} | {areas(golden)} |\n" for block, golden in goldens.items()),
        ]
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--golden", action="append", required=True)
    parser.add_argument("--output", default="")
    args = parser.parse_args(argv)
    files = runfiles.Create()
    assert files is not None

    def path(name: str) -> Path:
        resolved = files.Rlocation(name)
        if resolved is None:
            raise ValueError(f"runfile not found: {name}")
        return Path(resolved)

    try:
        goldens: dict[str, golden_pb2.GoldenFile] = {}
        for name in args.golden:
            source = path(name)
            block = source.name.removesuffix("_layout_golden.txtpb")
            if block in goldens:
                raise ValueError(f"duplicate golden for {block}")
            goldens[block] = text_format.Parse(
                source.read_text(), golden_pb2.GoldenFile()
            )
        table_file.write(table(goldens, args.target), args.output)
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
