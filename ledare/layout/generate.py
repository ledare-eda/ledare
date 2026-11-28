"""What a block's layout action writes of its finished layout, as GDS and
as data (a binary Library, whose cells report the dummy transistors they
draw), its circuit as drawn (a binary Package: the schematic's, with the
cells' dummies and turned capacitors, `dummies.drawn`), of which an action
of its own writes the netlist that LVS compares it with
(ledare/sim/reference_netlist.py), its circuit (a binary Package), with
which extraction names the nets, and its golden test's canonical form of it
(a binary Drawing, golden.proto), which has what only a layout being drawn
knows: what it drew of each device and its rows' description. The block's
checks read these rather than drawing the layout again: the golden test the
Drawing, the cells and the circuit, the matching test and the spec checks
the cells (decisions/specs.md, "Area, power and delay"). A stick diagram's
and a procedural layout's drawing steps write them so: the drawing program
(ledare/layout/draw), and its Python reference by these
(ledare/layout/draw/draw_reference.py).
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from ledare.layout import cell_pb2, dummies, gds, turned
from ledare.layout.errors import LayoutError
from ledare.layout.golden import golden
from ledare.layout.layout import Layout
from ledare.layout.tech import Tech


@dataclass(frozen=True)
class Outputs:
    """The paths of what a layout action writes of a finished layout: the
    drawn GDS, which the fill action fills, the cells, a binary Library,
    the golden test's Drawing, the circuit as drawn, of which LVS's netlist
    is written, and the circuit, binary Packages."""

    gds: str
    cells: str
    drawing: str
    drawn_circuit: str
    circuit: str


def write(layout: Layout, outputs: Outputs) -> None:
    """Writes the finished `layout` to `outputs`, as every layout action
    writes it (the drawing program, ledare/layout/draw), so that the checks read
    the same files of every layout."""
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
    library = cell.library(pdk.name)
    gds.write_library(library, Tech(pdk), outputs.gds)
    _write_cells(layout, library, outputs.cells, outputs.drawing)
    Path(outputs.drawn_circuit).write_bytes(
        dummies.drawn(
            block.package,
            dummies.by_module(cell),
            turned.by_module(library),
        ).SerializeToString(deterministic=True)
    )
    Path(outputs.circuit).write_bytes(
        block.package.SerializeToString(deterministic=True)
    )


def write_cells(layout: Layout, cells: str, drawing: str) -> cell_pb2.Library:
    """Writes the finished `layout`'s cells, a binary Library, to `cells`,
    and the golden test's Drawing of it to `drawing`, as `write` writes
    them; alone, of a subcell's own drawing (stick_format.md, "Subcells";
    ledare/layout/draw/draw_reference.py), which its placer's row of cells
    places, and which no GDS, netlist or circuit holds apart. Gives the
    Library."""
    library = layout.cell.library(layout.pdk.name)
    _write_cells(layout, library, cells, drawing)
    return library


def _write_cells(
    layout: Layout, library: cell_pb2.Library, cells: str, drawing: str
) -> None:
    """Writes `library`, the finished `layout`'s cells, to `cells`, and the
    golden test's Drawing of it to `drawing`."""
    Path(cells).write_bytes(library.SerializeToString(deterministic=True))
    drawn = golden.cell_drawing(layout.cell, layout.drawn, layout.describe())
    Path(drawing).write_bytes(drawn.SerializeToString(deterministic=True))
