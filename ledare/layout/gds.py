"""Writes cells to GDS, with the PDK's GDS layers.

Only the framework writes files; layout generators make `Cell`s.

Besides the shapes and pins, every net of a cell without a pin is labelled
with its name on one of its shapes on a metal, on the metal's drawing layer
(which Magic reads as the net's name, not a pin) and with GDS property
`names.NET_LABEL_PROPERTY`, so that extracted netlists have the schematic's
net names. (The pins' labels name their nets.) References carry their instance's name as property
`names.INSTANCE_NAME_PROPERTY`, which Magic reads as the instance's name.

The file is written in Rust, by the crate `cell_gds`, of the cells'
`Library` message, through ledare.layout._core, as gdstk wrote it, to the
byte (proposals/layout_in_rust.md). What gdstk alone does stays this
module's, given to the crate as GDS that gdstk wrote: the cells drawn
elsewhere, read and written again as gdstk holds them, and the union of a
net's shapes on a layer where G13 added a relaxed strip, gdstk's boolean.
"""

from __future__ import annotations

import datetime
import tempfile
from pathlib import Path

import gdstk

from ledare.layout import _core, cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech

# The database unit of the GDS files Ledare writes, in meters, for every PDK.
# GF180MCU's KLayout DRC deck requires 1 nm. Shapes stay on the PDK's grid.
PRECISION = 1e-9
# Coordinates in GDS files are in micrometers.
UNIT = 1e-6
# The modification time written into GDS files, rather than the time of
# writing, so that a layout gives the same file every time: Bazel then
# doesn't run DRC, LVS and extraction again for a layout that didn't change.
# The crate `cell_gds` writes the same dates.
TIMESTAMP = datetime.datetime(2000, 1, 1)
# The most vertices that gdstk writes a polygon with, cutting one of more
# into pieces, as `write_gds` does by default; 0 for none, whole, as gdstk
# holds a polygon before writing it.
FRACTURED = 199
WHOLE = 0


def _um(nm: int) -> float:
    return nm / 1000


def _written(library: gdstk.Library, max_points: int) -> bytes:
    """The GDS file that gdstk writes of `library`, as this module wrote
    every layout's before the crate `cell_gds`, its polygons of more than
    `max_points` vertices cut into pieces (`FRACTURED`), or none (`WHOLE`)."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "written.gds"
        library.write_gds(str(path), max_points=max_points, timestamp=TIMESTAMP)
        return path.read_bytes()


def _externals(cells: cell_pb2.Library, max_points: int) -> bytes:
    """gdstk's GDS of the cells of `cells` drawn elsewhere, with the cells
    that they place, in the order that the file holds them: a ValueError
    where one is named otherwise than its module, its GDS hasn't it or a
    cell that it places, or one that it places is named like another
    cell."""
    result = gdstk.Library(unit=UNIT, precision=PRECISION)
    made: set[str] = set()
    names = {cell.name for cell in cells.cells}
    for cell in sorted(cells.cells, key=lambda cell: cell.name):
        if not cell.HasField("external_gds"):
            continue
        name = cell.name
        gds, cell_name = cell.external_gds.gds, cell.external_gds.cell
        if cell_name != name:
            raise ValueError(f"external cell {cell_name} must be named {name}")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "external.gds"
            path.write_bytes(gds)
            external = gdstk.read_gds(str(path), unit=UNIT)
        found = {c.name: c for c in external.cells if isinstance(c, gdstk.Cell)}
        if name not in found:
            raise ValueError(f"the GDS of external cell {name} has no cell {name}")
        for dependency in [found[name], *found[name].dependencies(True)]:
            if not isinstance(dependency, gdstk.Cell):
                raise ValueError(f"external cell {name} refers to a missing cell")
            # A subcell named like one of Ledare's cells would be written in
            # its place.
            if dependency.name in made or (
                dependency.name != name and dependency.name in names
            ):
                raise ValueError(f"two cells are named {dependency.name}")
            made.add(dependency.name)
            result.add(dependency)
    return _written(result, max_points)


def _merged(groups: list[list[tuple[int, int, int, int]]], max_points: int) -> bytes:
    """gdstk's GDS of the union of each of `groups`' rectangles, in nm: a
    cell of each, named `merged` and its index, holding the polygons of
    gdstk's boolean of them."""
    result = gdstk.Library(unit=UNIT, precision=PRECISION)
    for index, rects in enumerate(groups):
        cell = result.new_cell(f"merged{index}")
        rectangles = [
            gdstk.rectangle((_um(x0), _um(y0)), (_um(x1), _um(y1)))
            for x0, y0, x1, y1 in rects
        ]
        cell.add(*gdstk.boolean(rectangles, [], "or", precision=0.001))
    return _written(result, max_points)


def _gds(cells: cell_pb2.Library, tech: Tech, max_points: int) -> bytes:
    """The file of `cells`, gdstk's polygons in it of more than `max_points`
    vertices cut into pieces, or none."""
    return _core.gds_file(
        cells.SerializeToString(deterministic=True),
        tech._core,
        lambda: _externals(cells, max_points),
        lambda groups: _merged(groups, max_points),
    )


def library(top: Cell, tech: Tech) -> gdstk.Library:
    """`top` and the cells it places, as a gdstk library: a ValueError where
    one is a subcell's (`Cell.subcell`). Its polygons are whole, as gdstk
    holds them until it writes them, which `write` cuts into pieces of 199
    vertices at most."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "library.gds"
        path.write_bytes(_gds(top.library(tech.name), tech, WHOLE))
        return gdstk.read_gds(str(path), unit=UNIT)


def write(top: Cell, tech: Tech, path: Path | str) -> None:
    """Writes `top` and the cells it places to a GDS file."""
    write_library(top.library(tech.name), tech, path)


def write_library(cells: cell_pb2.Library, tech: Tech, path: Path | str) -> None:
    """Writes the cells of `cells`, a cell's `library`, to a GDS file, as
    `write` writes the cell: a ValueError where one is a subcell's."""
    Path(path).write_bytes(_gds(cells, tech, FRACTURED))
