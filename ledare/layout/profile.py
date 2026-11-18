"""Profile a fresh drawing of a block at its built, typed parameters.

`ledare_block` and `ledare_variant` make `<name>_<pdk>_profile`, a manual
binary with the block's normal layout dependencies. For example:

    bazel run //<package>:<name>_<pdk>_profile -- \
        --limit=40 --sort=cumulative --output=scratch/layout.prof

Only `LayoutGenerator.draw` is profiled, including schematic generation and
finish checks. Imports, parameter parsing and reading a parent's children's
cells, which their layout actions drew and the layout places as its action
does (child_cells.py), happen before the profile starts; so a parent's
profile is of its own drawing, as its action's time is. The layout is drawn
afresh even if its generator already cached a cell. There is deliberately
no warm-up or repeat option.
The optional cProfile output can be read with Python's pstats module;
relative output paths are relative to where `bazel run` was invoked.
"""

from __future__ import annotations

import argparse
import cProfile
import importlib
import os
import pstats
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import TextIO

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare.layout import child_cells
from ledare.layout.child_cells import ChildCells
from ledare.layout.layout import Layout, LayoutGenerator
from ledare.pdk import pdk as pdk_lib

SORTS = ("cumulative", "time", "calls")


def profile_draw[P: Message](
    generator: LayoutGenerator[P],
    params: P,
    pdk: pdk_lib.Pdk,
    children: ChildCells | None = None,
    *,
    stream: TextIO,
    limit: int = 30,
    sort: str = "cumulative",
    output: Path | None = None,
) -> Layout:
    """Draw once under cProfile, given `children`, the cells of the blocks
    that it places, and print its top functions, even on failure. Full
    statistics are optionally written to `output`; no GDS, verification
    tools or simulations run. `draw` bypasses the generator's cell cache.
    """
    if limit <= 0:
        raise ValueError("limit must be positive")
    if sort not in SORTS:
        raise ValueError(f"sort must be one of {', '.join(SORTS)}")
    profiler = cProfile.Profile()
    try:
        return profiler.runcall(generator.draw, params, pdk, children)
    finally:
        if output is not None:
            output.parent.mkdir(parents=True, exist_ok=True)
            profiler.dump_stats(str(output))
            print(f"Wrote cProfile statistics to {output}", file=stream)
        # Keep paths: distinct routing modules have many identical function
        # names, and stripping directories would merge some of their rows.
        pstats.Stats(profiler, stream=stream).sort_stats(sort).print_stats(limit)


def _positive(value: str) -> int:
    limit = int(value)
    if limit <= 0:
        raise argparse.ArgumentTypeError("must be positive")
    return limit


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).is_file():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--layout", required=True, help="module:layout_generator")
    parser.add_argument(
        "--parameters-file", required=True, help="built typed parameters, in runfiles"
    )
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--block", required=True, help="the block or variant's label")
    parser.add_argument(
        "--child",
        action="append",
        default=[],
        dest="children",
        help="a parent's child, <field>|<target>|<module:function>|<path>",
    )
    parser.add_argument(
        "--child-cells",
        action="append",
        default=[],
        dest="child_cells",
        help="a child's cells, <field>|<path>, in runfiles",
    )
    parser.add_argument(
        "--limit", type=_positive, default=30, help="top functions (30)"
    )
    parser.add_argument(
        "--sort", choices=SORTS, default="cumulative", help="statistics sort order"
    )
    parser.add_argument("--output", help="optional cProfile statistics output path")
    args = arguments.parse(parser, argv)
    module, separator, attribute = args.layout.partition(":")
    if not separator or not module or not attribute:
        parser.error("--layout must be module:layout_generator")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    generator: LayoutGenerator[Message] = imported
    file = _runfile(args.parameters_file)
    params = parameters.parse(
        file.read_text(), generator.schematic.parameters_type, str(file)
    )
    pdk = pdk_lib.load(args.pdk)
    children = child_cells.read(args.children, args.child_cells, _runfile)
    output = (
        Path(os.environ.get("BUILD_WORKING_DIRECTORY", ".")) / args.output
        if args.output is not None
        else None
    )
    print(f"Profiling a fresh layout of {args.block} on {pdk.name}", flush=True)
    profile_draw(
        generator,
        params,
        pdk,
        children,
        stream=sys.stdout,
        limit=args.limit,
        sort=args.sort,
        output=output,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
