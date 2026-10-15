"""Writes cells to GDS, with the PDK's GDS layers.

Only the framework writes files; layout generators make `Cell`s.
"""

from __future__ import annotations

import datetime
import tempfile
from pathlib import Path

import gdstk

from ic.ledare.layout.cell import Cell
from ic.ledare.layout.tech import Tech

# The database unit of the GDS files Ledare writes, in meters, for every PDK.
# GF180MCU's KLayout DRC deck requires 1 nm. Shapes stay on the PDK's grid.
PRECISION = 1e-9
# Coordinates in GDS files are in micrometers.
UNIT = 1e-6
# The modification time written into GDS files, rather than the time of
# writing, so that a layout gives the same file every time: Bazel then
# doesn't run DRC, LVS and extraction again for a layout that didn't change.
TIMESTAMP = datetime.datetime(2000, 1, 1)


def _um(nm: int) -> float:
    return nm / 1000


def library(top: Cell, tech: Tech) -> gdstk.Library:
    """`top` and the cells it places, as a gdstk library."""
    result = gdstk.Library(unit=UNIT, precision=PRECISION)
    made: dict[str, gdstk.Cell] = {}
    cells = top.cells()
    # External cells first, with the cells they contain.
    for name in sorted(cells):
        cell = cells[name]
        if cell.external is None:
            continue
        gds, cell_name = cell.external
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
                dependency.name != name and dependency.name in cells
            ):
                raise ValueError(f"two cells are named {dependency.name}")
            made[dependency.name] = dependency
            result.add(dependency)

    def make(cell: Cell) -> gdstk.Cell:
        known = made.get(cell.name)
        if known is not None:
            return known
        out = gdstk.Cell(cell.name)
        made[cell.name] = out
        for shape in cell.shapes:
            gds = tech.layer(shape.layer).gds
            r = shape.rect
            out.add(
                gdstk.rectangle(
                    (_um(r.x0), _um(r.y0)),
                    (_um(r.x1), _um(r.y1)),
                    layer=gds.layer,
                    datatype=gds.datatype,
                )
            )
        for pin in cell.pins:
            layer = tech.layer(pin.layer)
            if not layer.HasField("pin") or not layer.HasField("label"):
                raise ValueError(f"{tech.name} has no pin layers for {pin.layer}")
            r = pin.rect
            out.add(
                gdstk.rectangle(
                    (_um(r.x0), _um(r.y0)),
                    (_um(r.x1), _um(r.y1)),
                    layer=layer.pin.layer,
                    datatype=layer.pin.datatype,
                )
            )
            out.add(
                gdstk.Label(
                    pin.net,
                    (_um(r.cx), _um(r.cy)),
                    layer=layer.label.layer,
                    texttype=layer.label.datatype,
                )
            )
        for instance in cell.instances:
            t = instance.transform
            out.add(
                gdstk.Reference(
                    make(instance.cell),
                    (_um(t.x), _um(t.y)),
                    rotation=t.rotation * 3.141592653589793 / 180,
                    x_reflection=t.mirror,
                )
            )
        if cell.external is None:
            result.add(out)
        return out

    make(top)
    return result


def write(top: Cell, tech: Tech, path: Path | str) -> None:
    """Writes `top` and the cells it places to a GDS file."""
    library(top, tech).write_gds(str(path), timestamp=TIMESTAMP)
