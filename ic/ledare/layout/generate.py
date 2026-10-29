"""Writes a block's layout, as GDS and as data (a binary Library, whose
cells report the dummy transistors they draw), the netlist LVS compares it
with (the schematic's, with the cells' dummies: see `dummies.py`), its
circuit (a binary Package), with which extraction names the nets, and its
golden test's canonical form of it (a binary Drawing, golden.proto), which
has what only a layout being drawn knows: what it drew of each device and
its rows' description. The block's checks read these rather than drawing
the layout again: the golden test the Drawing, the cells and the circuit,
the matching test and the spec checks the cells (decisions/specs.md, "Area,
power and delay").

Usage (see ic/ledare/ledare.bzl):

    generate --layout=module:generator --parameters-file=<path>
             --pdk=gf180mcuD --block=<label> --gds=<out.gds>
             --cells=<out.binpb> --drawing=<out.binpb>
             --spice=<out.spice> --circuit=<out.binpb>

A layout that can't be drawn, or a schematic that can't be built, fails
the action, saying which block's on which process, before the error and
its traceback; everything that reads the layout then fails to build.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import parameters
from ic.ledare.layout import dummies, gds, golden
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:attribute, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--layout", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--block", required=True, help="the block's label")
    parser.add_argument("--gds", required=True)
    parser.add_argument("--cells", required=True)
    parser.add_argument("--drawing", required=True)
    parser.add_argument("--spice", required=True)
    parser.add_argument("--circuit", required=True)
    args = parser.parse_args(argv)

    imported = _import(args.layout)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    generator: LayoutGenerator[Message] = imported
    pdk = pdk_lib.load(args.pdk)
    params = parameters.parse(
        Path(args.parameters_file).read_text(),
        generator.schematic.parameters_type,
        args.parameters_file,
    )
    try:
        layout = generator.draw(params, pdk)
    except Exception:
        print(
            f"The layout of {args.block} on {pdk.name} can't be drawn: building "
            "its schematic or drawing its layout failed (below). Nothing that "
            "reads the layout can be built until it can: its DRC, LVS, "
            "extraction, golden, matching and symmetry tests, and, if the block "
            "has a spec, its spec checks and their planning.",
            file=sys.stderr,
            flush=True,
        )
        raise
    cell = layout.cell
    block = layout.schematic
    gds.write(cell, Tech(pdk), args.gds)
    library = cell.library(pdk.name)
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))
    drawing = golden.cell_drawing(
        cell, layout.drawn, layout.describe(), layout.completed
    )
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.spice).write_text(
        dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
    )
    Path(args.circuit).write_bytes(block.package.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
