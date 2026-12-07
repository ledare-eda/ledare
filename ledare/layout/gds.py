# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes cells to GDS, with the PDK's GDS layers.

Only the framework writes files; layout generators make `Cell`s.

Besides the shapes and pins, each pin's net is named by its pin's label,
and a net without a pin is labelled once with its name only where it has
metal or diffusion: a net on metal at the centre, snapped down to the grid,
of the lowest-left of its shapes on its lowest metal, on the metal's drawing
layer (which Magic reads as the net's name, not a pin); a net without metal
but on diffusion, a region that the rows draw without a contact, on the
diffusion's drawing layer, at a grid point strictly inside a grid-shrunk
rectangle of its diffusion and off the cell's poly, a ValueError where it
has none (cell_gds.rs's `on_diffusion`; decisions/signoff.md, "A net
without metal is labelled on its diffusion, ..."); each with GDS property
`names.NET_LABEL_PROPERTY`, so that extracted netlists have the schematic's
net names. A net on neither, as one of poly or a well alone, has no label. References carry
their instance's name as property `names.INSTANCE_NAME_PROPERTY`, which
Magic reads as the instance's name.

The file is written in Rust, by the crate `cell_gds`, of the cells'
`Library` message, through ledare.layout._core, as gdstk wrote it, but the
union of a net's shapes on a layer where G13 added a relaxed strip, which
the crate `outlines` makes, a polygon of each region, in a form of its own
(proposals/done/layout_in_rust.md). The cells drawn elsewhere are read from their
GDS by the crate `gds` and written as gdstk held them, their content
gdstk's but not their bytes (decisions/layout_library.md, "Cells drawn
elsewhere are read and written on gds/, ...").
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


def _gds(cells: cell_pb2.Library, tech: Tech, cut: bool) -> bytes:
    """The file of `cells`, its polygons of more vertices than the crate
    `cell_gds`'s limit (`FRACTURED`, gdstk's 199) cut into pieces where
    `cut`, and a cell drawn elsewhere with one refused; else every polygon
    whole."""
    return _core.gds_file(cells.SerializeToString(deterministic=True), tech._core, cut)


def library(top: Cell, tech: Tech) -> gdstk.Library:
    """`top` and the cells it places, as a gdstk library: a ValueError where
    one is a subcell's (`Cell.subcell`), or where a net without metal has no
    place for its label on its diffusion. Its polygons are whole: the unions
    of relaxed strips, which `write` cuts into pieces at `cell_gds`'s limit,
    and the cells drawn elsewhere's, which `write` refuses past it."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "library.gds"
        path.write_bytes(_gds(top.library(tech.name), tech, cut=False))
        return gdstk.read_gds(str(path), unit=UNIT)


def write(top: Cell, tech: Tech, path: Path | str) -> None:
    """Writes `top` and the cells it places to a GDS file."""
    write_library(top.library(tech.name), tech, path)


def write_library(cells: cell_pb2.Library, tech: Tech, path: Path | str) -> None:
    """Writes the cells of `cells`, a cell's `library`, to a GDS file, as
    `write` writes the cell, its unions cut at `cell_gds`'s limit: a
    ValueError where one is a subcell's, a cell drawn elsewhere with a
    polygon of more vertices than the limit, or a net without metal has no
    place for its label on its diffusion."""
    Path(path).write_bytes(_gds(cells, tech, cut=True))
