# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The MOSFET fingers of a cell, recognised from its shapes.

`cell.proto` says how a transistor is drawn: diffusion under a gate has no
net. So a finger is a `diff` shape without a net, its channel; its gate is
the net of the `poly` that crosses the channel, past it on two opposite
sides, which gives the gate's direction; its source and drain are the nets
of the `diff` shapes that touch the channel on the other two sides; and its
device is the MOSFET of the cell's module with that gate and those two
nets, or the dummy that the cell reports with them (`Cell.dummies`: the
rows' dummy fingers at their ends, which the schematic doesn't have).
`fingers` finds every finger of a cell and of the cells placed in it,
flat, where it is in the cell: rows, transistors drawn with shapes and
blocks placed in a cell alike. It reads the cell as drawn, not what the
code that drew it says it drew, so that the matching test, which measures
fingers (ledare/signoff/matching/matching.py), doesn't trust the code it checks.

With each finger come what that test measures: which side its source is
on, the run of diffusion it is in, and the n-wells' edges near it; and the
diffusion that its source's and its drain's current enter, which the
electromigration check reads (ledare/signoff/electromigration). A finger
of a placed block is found from its own cell's shapes, with its module's
nets; its diffusion and wells are anyone's, as a parent's shapes beside a
block's rows change them.

A channel is an error if no device of its module, and no dummy of its
cell, has its gate and its two nets, or more than one does: parallel
devices of one polarity on the same nets can't be told apart, whatever
their cell (LVS merges those of one cell and length), and nor can a dummy
and a device of its polarity on its nets. Dummies on one set of nets are
told apart by their size, as the cell reports one per key (cell.proto's
`dummies`); and candidates of two polarities, devices or dummies, by the
implant that covers the channel whole, and the other none of it, which
the finger's own cell draws: an NMOS's `nplus`, a PMOS's `pplus`; but not
dummies none of which is the channel's size (decisions/layout_library.md,
"A layout flattens each subcell ..."). So is a device or a dummy of which
the cell has other than its fingers times its multiplier. The shapes of
cells drawn elsewhere (external GDS) aren't known, so neither are their
fingers.

`fingers` is the crate `fingers` (fingers.rs, `recognised`), which this
module calls through ledare.layout._core (proposals/layout_in_rust.md,
step 3), as `channels` and the recognition of each channel already were.
It takes exactly what it states: `cell` a `Cell`, whose shapes and cells
it reads by `Cell.flat` and `Cell.walk`, Ledare's own code, as the Python
read them, each of them a `Shape` and a `Cell` and each dummy a circuit_pb2
`Device`; and `package` a circuit_pb2 `Package`. Each message is taken as
protobuf's serializer writes it: one whose bytes don't decode and encode
back to themselves is a ValueError. Anything else is a TypeError that names
its type. Names are valid Unicode text: a lone surrogate is a
UnicodeEncodeError. The n-wells' edges near a channel are ordered and
bounded by their squared distances in ints, which order them as
`Edge.distance`, Python's `math.hypot`, did, exactly, at these distances.
`Finger`'s and `Edge`'s own accessors stay here, as the values' own.
"""

from __future__ import annotations

import math
from collections.abc import Collection, Mapping
from dataclasses import dataclass
from typing import Literal

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect, Within

# Which way a gate runs over its channel: "y" for a gate along y (as rows
# draw every gate), with the source and drain left and right of it; "x" for
# one along x, with them below and above it.
Direction = Literal["x", "y"]
# A side of a channel.
Side = Literal["left", "right", "bottom", "top"]

# How far from a channel the n-wells' edges are given (`Finger.wells`): as
# far as the matching checks look for the well-proximity effect
# (fingers.rs, `WELL_REACH_NM`).
WELL_REACH_NM = 20000


class FingerError(ValueError):
    """Channels of a cell that aren't fingers of one device, or devices with
    other than their fingers in the cell. `problems` lists them all."""

    def __init__(self, cell: str, problems: list[str]) -> None:
        super().__init__(
            f"{cell}: its fingers aren't the schematic's MOSFETs':\n  "
            + "\n  ".join(problems)
        )
        self.problems = problems


@dataclass(frozen=True)
class Edge:
    """A straight piece of the n-wells' outline, from (x0, y0) to (x1, y1):
    along x (y0 == y1) or along y (x0 == x1), in nm."""

    x0: int
    y0: int
    x1: int
    y1: int

    def distance(self, rect: Rect) -> float:
        """The distance from the edge to `rect`, in nm; 0 if it touches."""
        dx = max(0, self.x0 - rect.x1, rect.x0 - self.x1)
        dy = max(0, self.y0 - rect.y1, rect.y0 - self.y1)
        return math.hypot(dx, dy)


@dataclass(frozen=True)
class Finger:
    """A finger of a MOSFET, where it is in the cell (nm)."""

    # The path of instances that the finger's cell is placed by, as
    # `Cell.flat` names it: "" for the cell's own, "X1/X3" two levels down.
    path: str
    # The module of the finger's cell, which the cell is named after.
    module: str
    # The device, a MOSFET of `module`, or a dummy that the cell reports.
    device: str
    # Where the gate crosses the diffusion.
    channel: Rect
    direction: Direction
    # The side of the channel that the device's source is on: left or right
    # of a gate along y, below or above one along x. None if the device's
    # source and drain are one net.
    source: Side | None
    # The run of diffusion that the channel is in: from the channel along
    # its length, both ways, as far as diffusion as wide as the channel
    # goes on.
    diffusion: Rect
    # The diffusion that the device's source's current enters, and its
    # drain's, by their indices among the cell's shapes flat, as
    # `Cell.flat` gives them: of the finger's own cell's diffusion with a
    # net, the first that touches the channel on the side of each, as the
    # recognition finds their nets; where the source and drain are one net
    # (`source` None), the source's on the left (below, for a gate along x).
    source_diffusion: int
    drain_diffusion: int
    # How the channel lies against the n-wells: in them, out of them, or
    # across an edge of one.
    well: Within
    # The connected n-well that holds the channel, the n-well shapes that
    # touch, by the index of its first among the cell's (`Region`); None
    # where it lies in none.
    region: int | None
    # The pieces of the n-wells' outline within WELL_REACH_NM of the
    # channel, nearest first: of the well that it is in, or of those
    # beside it.
    wells: tuple[Edge, ...]
    # Whether `device` is a dummy that the cell reports, not a schematic
    # device.
    dummy: bool = False

    @property
    def name(self) -> str:
        """The device, with its path: "M1", "X1/M1"."""
        return f"{self.path}/{self.device}" if self.path else self.device

    @property
    def length(self) -> int:
        """The gate's length: the channel's extent across the gate."""
        return self.channel.width if self.direction == "y" else self.channel.height

    @property
    def width(self) -> int:
        """The finger's width: the channel's extent along the gate."""
        return self.channel.height if self.direction == "y" else self.channel.width

    @property
    def sa(self) -> int:
        """The diffusion's length from the gate to the run's end on its left
        (below, for a gate along x)."""
        if self.direction == "y":
            return self.channel.x0 - self.diffusion.x0
        return self.channel.y0 - self.diffusion.y0

    @property
    def sb(self) -> int:
        """The diffusion's length from the gate to the run's end on its right
        (above, for a gate along x)."""
        if self.direction == "y":
            return self.diffusion.x1 - self.channel.x1
        return self.diffusion.y1 - self.channel.y1


def fingers(cell: Cell, package: circuit_pb2.Package) -> list[Finger]:
    """Every MOSFET finger of finished `cell` and of the cells placed in
    it, flat, by path and then from the bottom left, the dummies that the
    cells report among them; `package` has the modules of the circuit,
    which the cells are named after. Raises a FingerError listing every
    channel that isn't a finger of exactly one device or dummy, and every
    device and dummy of a cell whose fingers there are other than its
    fingers times its multiplier."""
    return _core.fingers_of(cell, package)


def channels(
    shapes: Collection[Shape], mosfets: Mapping[str, circuit_pb2.Mosfet]
) -> list[tuple[str, Rect]]:
    """The channels among a cell's own `shapes` that are each a finger of
    one of `mosfets`, a module's, as `fingers` recognises them, with the
    device of each, from the bottom left: before the cell is finished, as
    a routing statement over matched devices' gates reads them, the
    implants among `shapes` telling candidates of two polarities apart (the
    rows' dummies, which the cell reports once finished, and channels of no
    device, or of several, are left out, which `fingers` names). The crate
    `fingers` recognises them (fingers.rs), as it does each channel of
    `fingers`, through ledare.layout._core."""
    return _core.finger_channels(shapes, mosfets)


def edges(rects: list[Rect] | tuple[Rect, ...]) -> list[Edge]:
    """The outline of the union of `rects`, as straight pieces: where the
    union is on one side of a line and not on the other. Pieces along one
    line are joined; edges inside the union are left out. The crate
    `fingers` draws it (fingers.rs, `edges`), as `fingers` reads the
    n-wells' outline, through ledare.layout._core: `rects` exactly a list
    or a tuple of `Rect`s, anything else a TypeError that names its
    type."""
    return _core.finger_edges(rects)
