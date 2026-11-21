"""Writes cells to GDS, with the PDK's GDS layers.

Only the framework writes files; layout generators make `Cell`s.

Besides the shapes and pins, every net of a cell without a pin is labelled
with its name on one of its shapes on a metal, on the metal's drawing layer
(which Magic reads as the net's name, not a pin) and with GDS property
`names.NET_LABEL_PROPERTY`, so that extracted netlists have the schematic's
net names. (The pins' labels name their nets.) References carry their instance's name as property
`names.INSTANCE_NAME_PROPERTY`, which Magic reads as the instance's name.
"""

from __future__ import annotations

import datetime
import tempfile
from pathlib import Path

import gdstk

from ledare.layout.cell import Cell, Shape
from ledare.layout.names import INSTANCE_NAME_PROPERTY, NET_LABEL, NET_LABEL_PROPERTY
from ledare.layout.tech import Tech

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
    """`top` and the cells it places, as a gdstk library: a ValueError where
    one is a subcell's (`Cell.subcell`)."""
    result = gdstk.Library(unit=UNIT, precision=PRECISION)
    made: dict[str, gdstk.Cell] = {}
    cells = top.cells()
    # A subcell's cell is a cut of its placer's block, which its placer
    # flattens; no GDS holds it, alone or placed (stick_format.md,
    # "Subcells").
    subcells = sorted(name for name, cell in cells.items() if cell.subcell)
    if subcells:
        raise ValueError(
            f"{top.name}: the subcell's cell {', '.join(subcells)}, a cut of its "
            "block, which no GDS holds: its placer flattens it"
        )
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
        by_net: dict[tuple[str, str], list[Shape]] = {}
        merged_keys = {
            (shape.layer, shape.net)
            for shape in cell.shapes
            if shape.relaxed_strip and shape.layer in (*tech.metals, "poly")
        }
        for shape in cell.shapes:
            key = (shape.layer, shape.net)
            if key in merged_keys:
                by_net.setdefault(key, []).append(shape)
        emitted: set[tuple[str, str]] = set()
        for shape in cell.shapes:
            gds = tech.layer(shape.layer).gds
            key = (shape.layer, shape.net)
            if key in merged_keys:
                if key in emitted:
                    continue
                emitted.add(key)
                rectangles = [
                    gdstk.rectangle(
                        (_um(part.rect.x0), _um(part.rect.y0)),
                        (_um(part.rect.x1), _um(part.rect.y1)),
                    )
                    for part in by_net[key]
                ]
                out.add(
                    *gdstk.boolean(
                        rectangles,
                        [],
                        "or",
                        precision=0.001,
                        layer=gds.layer,
                        datatype=gds.datatype,
                    )
                )
                continue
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
        for net, shape in sorted(_labelled(cell, tech).items()):
            gds = tech.layer(shape.layer).gds
            r = shape.rect
            label = gdstk.Label(
                net,
                (_um(tech.snap_down(r.cx)), _um(tech.snap_down(r.cy))),
                layer=gds.layer,
                texttype=gds.datatype,
            )
            label.set_gds_property(NET_LABEL_PROPERTY, NET_LABEL)
            out.add(label)
        for instance in cell.instances:
            t = instance.transform
            reference = gdstk.Reference(
                make(instance.cell),
                (_um(t.x), _um(t.y)),
                rotation=t.rotation * 3.141592653589793 / 180,
                x_reflection=t.mirror,
            )
            reference.set_gds_property(INSTANCE_NAME_PROPERTY, instance.name)
            out.add(reference)
        if cell.external is None:
            result.add(out)
        return out

    make(top)
    return result


def _labelled(cell: Cell, tech: Tech) -> dict[str, Shape]:
    """The shape of each of `cell`'s nets that its label goes on: one on the
    lowest metal the net has a shape on, the lowest-left of them. Nets with
    pins have none: their pins' labels name them, and Magic joins pieces
    with the same label, so a second label would hide a break between them
    from LVS."""
    pins = {pin.net for pin in cell.pins}
    chosen: dict[str, Shape] = {}

    def key(shape: Shape) -> tuple[int, int, int, int, int]:
        r = shape.rect
        return (tech.metals.index(shape.layer), r.y0, r.x0, r.y1, r.x1)

    for shape in cell.shapes:
        if not shape.net or shape.net in pins or shape.layer not in tech.metals:
            continue
        known = chosen.get(shape.net)
        if known is None or key(shape) < key(known):
            chosen[shape.net] = shape
    return chosen


def write(top: Cell, tech: Tech, path: Path | str) -> None:
    """Writes `top` and the cells it places to a GDS file."""
    library(top, tech).write_gds(str(path), timestamp=TIMESTAMP)
