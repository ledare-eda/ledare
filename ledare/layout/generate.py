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

A parent places its children as the cells that their own layout actions
drew, which it reads, never drawing them: each child a `--child` argument,
"<field>|<target>|<module:function>|<path>", its parameters' field, its
target, its schematic generator and its built parameter file, and its
cells a `--child-cells` argument, "<field>|<path>" (see child_cells.py).

Usage (see ledare/layout/layout.bzl):

    generate --layout=module:generator --parameters-file=<path>
             --pdk=gf180mcuD --block=<label> --gds=<out.gds>
             --cells=<out.binpb> --drawing=<out.binpb>
             --spice=<out.spice> --circuit=<out.binpb>
             [--child=<field>|<target>|<module:function>|<path> ...]
             [--child-cells=<field>|<path> ...]

A layout that can't be drawn, or a schematic that can't be built, fails
the action, saying which block's on which process, before the error and
its traceback; everything that reads the layout then fails to build.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import Message

from ledare import parameters
from ledare.layout import child_cells, dummies, gds, golden, turned
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout, LayoutGenerator
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib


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
    parser.add_argument("--child", action="append", default=[], dest="children")
    parser.add_argument(
        "--child-cells", action="append", default=[], dest="child_cells"
    )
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
        layout = generator.draw(
            params, pdk, child_cells.read(args.children, args.child_cells)
        )
    except Exception:
        print(
            f"The layout of {args.block} on {pdk.name} can't be drawn: building "
            "its schematic or drawing its layout failed (below). Nothing that "
            "reads the layout can be built until it can: every check of the "
            "layout and its golden test, and, if the block has a spec, its spec "
            "checks and their planning.",
            file=sys.stderr,
            flush=True,
        )
        raise
    write(layout, Outputs(args.gds, args.cells, args.drawing, args.spice, args.circuit))
    return 0


@dataclass(frozen=True)
class Outputs:
    """The paths of what a layout action writes of a finished layout: the
    drawn GDS, which the fill action fills, the cells, a binary Library,
    the golden test's Drawing, LVS's netlist and the circuit, a binary
    Package."""

    gds: str
    cells: str
    drawing: str
    spice: str
    circuit: str


def write(layout: Layout, outputs: Outputs) -> None:
    """Writes the finished `layout` to `outputs`, as every layout action
    writes it, a Python layout's here and a stick diagram's
    (ledare/layout/stick/stick_layout.py), so that the checks read the
    same files of either."""
    pdk = layout.pdk
    cell = layout.cell
    block = layout.schematic
    # A subcell's own drawing is a cut of its block, which its placer
    # places and flattens: no file of the block's holds it alone.
    if layout.part is not None:
        raise LayoutError(
            f"{cell.name}: a subcell's own drawing, a cut of {block.name}, which "
            "its placer flattens, so no file of the block's holds it alone "
            '(stick_format.md, "Subcells")'
        )
    # A subcell stays placed through its placer's checks, and its placer's
    # `finish` doesn't flatten it yet, so no file holds it.
    placed = sorted(
        f"{path}/{i.name}" if path else i.name
        for path, c in cell.walk()
        for i in c.instances
        if i.cell.subcell
    )
    if placed:
        raise LayoutError(
            f"{block.name}: it places the subcell {', '.join(placed)}, which its "
            "finished cell holds placed, as its flatten isn't built yet, so no "
            'file can hold it (stick_format.md, "Subcells")'
        )
    gds.write(cell, Tech(pdk), outputs.gds)
    library = cell.library(pdk.name)
    Path(outputs.cells).write_bytes(library.SerializeToString(deterministic=True))
    drawing = golden.cell_drawing(
        cell, layout.drawn, layout.describe(), layout.completed
    )
    Path(outputs.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(outputs.spice).write_text(
        dummies.netlist(
            block.package,
            dummies.by_module(cell),
            pdk.descriptor,
            turned.by_module(library),
        )
    )
    Path(outputs.circuit).write_bytes(
        block.package.SerializeToString(deterministic=True)
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
