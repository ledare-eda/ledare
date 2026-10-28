"""Check or update the area column in the blocks' README from layout goldens.

    bazel test //ic/blocks:area_table_check
    bazel run //ic/blocks:area_table -- --update

Only the measured areas change; budgets and their reasons remain authored.
"""

from __future__ import annotations

import argparse
import math
import os
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.layout import golden_pb2

_HEADER = "| Block | Area, sky130A / gf180mcuD |"
_PDKS = ("sky130A", "gf180mcuD")


def areas(golden: golden_pb2.GoldenFile) -> str:
    """The README's rounded areas, with a dash for an unsupported PDK."""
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


def updated(readme: str, goldens: Mapping[str, golden_pb2.GoldenFile]) -> str:
    """Replace just the area cells, requiring one golden per table row."""
    lines = readme.splitlines(keepends=True)
    headers = [i for i, line in enumerate(lines) if line.startswith(_HEADER)]
    if len(headers) != 1:
        raise ValueError("expected one Area and power table")
    seen: set[str] = set()
    i = headers[0] + 2  # Skip the header and its Markdown separator.
    while i < len(lines) and lines[i].startswith("|"):
        cells = lines[i].split("|")
        if len(cells) != 8:
            raise ValueError(f"expected six table cells: {lines[i].strip()}")
        block = cells[1].strip()
        if block in seen:
            raise ValueError(f"duplicate area row: {block}")
        if block not in goldens:
            raise ValueError(f"{block}: no golden supplied for this area row")
        seen.add(block)
        cells[2] = f" {areas(goldens[block])} "
        lines[i] = "|".join(cells)
        i += 1
    if seen != goldens.keys():
        raise ValueError(
            f"goldens without area rows: {', '.join(sorted(goldens.keys() - seen))}"
        )
    return "".join(lines)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--readme", required=True)
    parser.add_argument("--golden", action="append", required=True)
    parser.add_argument("--update", action="store_true")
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
            block = source.name.removesuffix("_layout_golden.textproto")
            if block in goldens:
                raise ValueError(f"duplicate golden for {block}")
            goldens[block] = text_format.Parse(
                source.read_text(), golden_pb2.GoldenFile()
            )
        before = path(args.readme).read_text()
        after = updated(before, goldens)
        if args.update:
            root = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
            if root is None:
                raise ValueError("use bazel run to update the source README")
            (Path(root) / "ic/blocks/README.md").write_text(after)
        elif before != after:
            for old, new in zip(before.splitlines(), after.splitlines(), strict=True):
                if old != new:
                    print(
                        f"{old.split('|')[1].strip()}: expected {new.split('|')[2].strip()}",
                        file=sys.stderr,
                    )
            print("Run bazel run //ic/blocks:area_table -- --update", file=sys.stderr)
            return 1
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
