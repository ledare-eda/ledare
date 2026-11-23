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
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Literal, cast

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect, Region, Within

# Which way a gate runs over its channel: "y" for a gate along y (as rows
# draw every gate), with the source and drain left and right of it; "x" for
# one along x, with them below and above it.
Direction = Literal["x", "y"]
# A side of a channel.
Side = Literal["left", "right", "bottom", "top"]

# How far from a channel the n-wells' edges are given (`Finger.wells`): as
# far as the matching checks look for the well-proximity effect.
WELL_REACH_NM = 20000

# The implants, as every descriptor names them, which tell a channel's
# polarity where its candidates are of two (fingers.rs, `polarity`).
_IMPLANTS = ("nplus", "pplus")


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
    modules = {module.name: module for module in package.modules}
    flat = list(cell.flat())
    diffusion = [(path, s.scope, s.rect) for path, s in flat if s.layer == "diff"]
    outline = edges(s.rect for _, s in flat if s.layer == "nwell")
    wells = Region(s.rect for _, s in flat if s.layer == "nwell")
    # Each cell's shapes, by their indices among `flat`.
    by_path: dict[str, list[int]] = defaultdict(list)
    for k, (path, _) in enumerate(flat):
        by_path[path].append(k)
    found: list[Finger] = []
    problems: list[str] = []
    for path, placed in cell.walk():
        if placed.external is not None:
            continue
        module = modules.get(placed.name)
        where = f"{path} ({placed.name})" if path else placed.name
        if module is None:
            problems.append(f"{where}: the circuit has no module {placed.name}")
            continue
        mosfets = {
            d.name: d.mosfet
            for d in module.netlist.devices
            if d.WhichOneof("kind") == "mosfet"
        }
        dummies = {d.name: d.mosfet for d in placed.dummies}
        shapes = [flat[k][1] for k in by_path[path]]
        polys = [s for s in shapes if s.layer == "poly" and s.net]
        regions_at = [
            k for k in by_path[path] if flat[k][1].layer == "diff" and flat[k][1].net
        ]
        regions = [flat[k][1] for k in regions_at]
        implants = [s for s in shapes if s.layer in _IMPLANTS]
        own: list[Finger] = []
        recognition = _core.Fingers(
            polys, regions, implants, mosfets | dummies, dummies
        )
        for drawn in (s for s in shapes if s.layer == "diff" and not s.net):
            channel = drawn.rect
            recognised, wrong = recognition.finger(channel)
            if recognised is None:
                problems.append(f"{where}: channel at {channel}{wrong}")
                continue
            device, gate, end, (source_at, drain_at) = recognised
            direction, source = cast(Direction, gate), cast(Side | None, end)
            # Its run in its own cell is its own drawing's, the cell's or a
            # flattened subcell's (`Shape.scope`): another drawing's
            # diffusion that touches it there is no part of its source,
            # as the source taps hold each drawing's rows to its own
            # shapes. Another cell's joins it as drawn.
            run = _run(
                channel,
                direction,
                [r for p, scope, r in diffusion if p != path or scope == drawn.scope],
            )
            well, region = wells.lying(channel)
            nearby = [e for e in outline if e.distance(channel) <= WELL_REACH_NM]
            nearby.sort(key=lambda e: (e.distance(channel), e.x0, e.y0, e.x1, e.y1))
            own.append(
                Finger(
                    path=path,
                    module=placed.name,
                    device=device,
                    channel=channel,
                    direction=direction,
                    source=source,
                    diffusion=run,
                    source_diffusion=regions_at[source_at],
                    drain_diffusion=regions_at[drain_at],
                    well=well,
                    region=region,
                    wells=tuple(nearby),
                    dummy=device in dummies,
                )
            )
        counts: dict[str, int] = defaultdict(int)
        for finger in own:
            counts[finger.device] += 1
        for name, m in sorted(mosfets.items()):
            expected = m.fingers * m.multiplier
            if counts[name] != expected:
                what = "finger" if expected == 1 else "fingers"
                problems.append(
                    f"{where}: {name} has {expected} {what} in the schematic but "
                    f"{counts[name]} in the cell"
                )
        for name, m in sorted(dummies.items()):
            expected = m.fingers * m.multiplier
            if counts[name] != expected:
                what = "finger" if expected == 1 else "fingers"
                problems.append(
                    f"{where}: dummy {name} has {expected} {what} as the cell "
                    f"reports it but {counts[name]} drawn"
                )
        found += own
    if problems:
        raise FingerError(cell.name, problems)
    found.sort(key=lambda f: (f.path, f.channel.y0, f.channel.x0))
    return found


def channels(
    shapes: Sequence[Shape], mosfets: Mapping[str, circuit_pb2.Mosfet]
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


def _run(channel: Rect, direction: Direction, diffusion: Sequence[Rect]) -> Rect:
    """The run of diffusion that `channel` is in: the diffusion as wide as
    the channel (across its length), joined along its length."""
    if direction == "y":
        spans = [
            (r.x0, r.x1) for r in diffusion if r.y0 <= channel.y0 and r.y1 >= channel.y1
        ]
        low, high = _joined(spans, channel.x0, channel.x1)
        return Rect(low, channel.y0, high, channel.y1)
    spans = [
        (r.y0, r.y1) for r in diffusion if r.x0 <= channel.x0 and r.x1 >= channel.x1
    ]
    low, high = _joined(spans, channel.y0, channel.y1)
    return Rect(channel.x0, low, channel.x1, high)


def _joined(spans: Iterable[tuple[int, int]], low: int, high: int) -> tuple[int, int]:
    """The union of `spans` that touch, about the span from `low` to
    `high`, which is among them."""
    for start, end in _union(spans):
        if start <= low and high <= end:
            return start, end
    return low, high


def _union(spans: Iterable[tuple[int, int]]) -> list[tuple[int, int]]:
    """`spans` joined where they overlap or touch, in order."""
    out: list[tuple[int, int]] = []
    for start, end in sorted(spans):
        if out and start <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], end))
        else:
            out.append((start, end))
    return out


def _minus(
    a: Sequence[tuple[int, int]], b: Sequence[tuple[int, int]]
) -> list[tuple[int, int]]:
    """The parts of the joined spans `a` outside the joined spans `b`."""
    out: list[tuple[int, int]] = []
    for start, end in a:
        pieces = [(start, end)]
        for cut_start, cut_end in b:
            kept: list[tuple[int, int]] = []
            for p_start, p_end in pieces:
                if cut_end <= p_start or cut_start >= p_end:
                    kept.append((p_start, p_end))
                    continue
                if cut_start > p_start:
                    kept.append((p_start, cut_start))
                if cut_end < p_end:
                    kept.append((cut_end, p_end))
            pieces = kept
        out += pieces
    return out


def edges(rects: Iterable[Rect]) -> list[Edge]:
    """The outline of the union of `rects`, as straight pieces: where the
    union is on one side of a line and not on the other. Pieces along one
    line are joined; edges inside the union are left out."""
    rects = list(rects)
    out: list[Edge] = []
    for vertical in (True, False):
        lines = sorted(
            {r.x0 for r in rects} | {r.x1 for r in rects}
            if vertical
            else {r.y0 for r in rects} | {r.y1 for r in rects}
        )
        for at in lines:
            # The union's spans along the line just before it and just
            # after it.
            if vertical:
                before = _union((r.y0, r.y1) for r in rects if r.x0 < at <= r.x1)
                after = _union((r.y0, r.y1) for r in rects if r.x0 <= at < r.x1)
            else:
                before = _union((r.x0, r.x1) for r in rects if r.y0 < at <= r.y1)
                after = _union((r.x0, r.x1) for r in rects if r.y0 <= at < r.y1)
            for start, end in _union(_minus(before, after) + _minus(after, before)):
                if vertical:
                    out.append(Edge(at, start, at, end))
                else:
                    out.append(Edge(start, at, end, at))
    return out
