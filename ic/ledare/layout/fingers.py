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
fingers (ic/ledare/layout/matching.py), doesn't trust the code it checks.

With each finger come what that test measures: which side its source is
on, the run of diffusion it is in, and the n-wells' edges near it. A finger
of a placed block is found from its own cell's shapes, with its module's
nets; its diffusion and wells are anyone's, as a parent's shapes beside a
block's rows change them.

A channel is an error if no device of its module, and no dummy of its
cell, has its gate and its two nets, or more than one does: parallel
devices on the same nets can't be told apart, whatever their polarity or
cell (LVS merges those of one cell and length), and nor can a dummy and a
device on its nets; dummies on one set of nets are told apart by their
size, as the cell reports one per size. So is a device or a dummy of
which the cell has other than its fingers times its multiplier. The
shapes of cells drawn elsewhere (external GDS) aren't known, so neither
are their fingers.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import Literal

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect

# Which way a gate runs over its channel: "y" for a gate along y (as rows
# draw every gate), with the source and drain left and right of it; "x" for
# one along x, with them below and above it.
Direction = Literal["x", "y"]
# A side of a channel.
Side = Literal["left", "right", "bottom", "top"]

# How far from a channel the n-wells' edges are given (`Finger.wells`): as
# far as the matching checks look for the well-proximity effect.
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
    # Whether the channel is in an n-well.
    well: bool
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
    diffusion = [s.rect for _, s in flat if s.layer == "diff"]
    outline = edges(s.rect for _, s in flat if s.layer == "nwell")
    wells = [s.rect for _, s in flat if s.layer == "nwell"]
    by_path: dict[str, list[Shape]] = defaultdict(list)
    for path, shape in flat:
        by_path[path].append(shape)
    found: list[Finger] = []
    problems: list[str] = []
    for path, placed in _cells(cell):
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
        shapes = by_path[path]
        polys = [s for s in shapes if s.layer == "poly" and s.net]
        regions = [s for s in shapes if s.layer == "diff" and s.net]
        own: list[Finger] = []
        for channel in (s.rect for s in shapes if s.layer == "diff" and not s.net):
            recognised = _finger(
                channel, polys, regions, mosfets | dummies, set(dummies)
            )
            if isinstance(recognised, str):
                problems.append(f"{where}: channel at {channel}{recognised}")
                continue
            device, direction, source = recognised
            run = _run(channel, direction, diffusion)
            within = [e for e in outline if e.distance(channel) <= WELL_REACH_NM]
            within.sort(key=lambda e: (e.distance(channel), e.x0, e.y0, e.x1, e.y1))
            own.append(
                Finger(
                    path=path,
                    module=placed.name,
                    device=device,
                    channel=channel,
                    direction=direction,
                    source=source,
                    diffusion=run,
                    well=any(_inside(channel, well) for well in wells),
                    wells=tuple(within),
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
    shapes: Iterable[Shape], mosfets: Mapping[str, circuit_pb2.Mosfet]
) -> list[tuple[str, Rect]]:
    """The channels among a cell's own `shapes` that are each a finger of
    one of `mosfets`, a module's, as `fingers` recognises them, with the
    device of each, from the bottom left: before the cell is finished, as
    a routing statement over matched devices' gates reads them (the rows'
    dummies, which the cell reports once finished, and channels of no
    device, or of several, are left out, which `fingers` names)."""
    shapes = list(shapes)
    polys = [s for s in shapes if s.layer == "poly" and s.net]
    regions = [s for s in shapes if s.layer == "diff" and s.net]
    found: list[tuple[str, Rect]] = []
    for channel in (s.rect for s in shapes if s.layer == "diff" and not s.net):
        recognised = _finger(channel, polys, regions, mosfets)
        if not isinstance(recognised, str):
            found.append((recognised[0], channel))
    found.sort(key=lambda f: (f[1].y0, f[1].x0, f[0]))
    return found


def _cells(cell: Cell, path: str = "") -> Iterator[tuple[str, Cell]]:
    """`cell` and the cells placed in it, each with its path, as `Cell.flat`
    names it."""
    yield path, cell
    for instance in cell.instances:
        yield from _cells(
            instance.cell, f"{path}/{instance.name}" if path else instance.name
        )


def _finger(
    channel: Rect,
    polys: Sequence[Shape],
    regions: Sequence[Shape],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    dummies: Collection[str] = (),
) -> tuple[str, Direction, Side | None] | str:
    """The device of the finger whose channel is `channel`, one of
    `mosfets`, which way its gate runs and which side its source is on; or
    what is wrong with it, to follow the channel's place in an error.
    `dummies` are those of `mosfets` that are dummies that the cell
    reports, which it reports apart by size where they are on the same
    nets: of those, the channel is the one of its width and length."""
    over = [p for p in polys if p.rect.overlaps(channel)]
    if not over:
        return " has no gate over it"
    gates = sorted({p.net for p in over})
    if len(gates) > 1:
        return f" has gates of {' and '.join(gates)} over it"
    gate = gates[0]
    box = Rect.bounding(p.rect for p in over)
    beside = {side: _beside(channel, side, regions) for side in _SIDES}
    # A gate crosses its channel: past it on two opposite sides, and over
    # it from one of the other two to the other. Poly past all four sides
    # crosses it the way that has diffusion on the other two.
    crossing: list[Direction] = []
    if box.y0 < channel.y0 and box.y1 > channel.y1:
        if box.x0 <= channel.x0 and box.x1 >= channel.x1:
            crossing.append("y")
    if box.x0 < channel.x0 and box.x1 > channel.x1:
        if box.y0 <= channel.y0 and box.y1 >= channel.y1:
            crossing.append("x")
    if len(crossing) > 1:
        crossing = [
            d for d in crossing if all(beside[side] for side in _ENDS[d])
        ] or crossing
    if len(crossing) != 1:
        return f" ({gate}): the poly over it doesn't cross it one way"
    direction = crossing[0]
    first, second = _ENDS[direction]
    for side in (first, second):
        if not beside[side]:
            return f" ({gate}): no diffusion on its {_NAMES[side]}"
        if len(beside[side]) > 1:
            nets = " and ".join(sorted(beside[side]))
            return f" ({gate}): diffusion of {nets} on its {_NAMES[side]}"
    a, b = next(iter(beside[first])), next(iter(beside[second]))
    candidates = [
        name
        for name, m in sorted(mosfets.items())
        if m.g == gate and {m.s, m.d} == {a, b}
    ]
    between = f" (gate {gate}, between {a} and {b})"
    if not candidates:
        if dummies:
            return f"{between} is no MOSFET of the module or dummy of the cell"
        return f"{between} is no MOSFET of the module"
    if len(candidates) > 1 and set(candidates) <= set(dummies):
        width, length = (
            (channel.height, channel.width)
            if direction == "y"
            else (channel.width, channel.height)
        )
        candidates = [
            name
            for name in candidates
            if (mosfets[name].finger_width_nm, mosfets[name].length_nm)
            == (width, length)
        ] or candidates
    if len(candidates) > 1:
        return (
            f"{between} is {' or '.join(candidates)}, which are on the same nets: "
            "the fingers of parallel devices can't be told apart (LVS merges "
            "those of one cell and length)"
        )
    device = candidates[0]
    m = mosfets[device]
    source: Side | None = None
    if m.s != m.d:
        source = first if a == m.s else second
    return device, direction, source


_SIDES: tuple[Side, ...] = ("left", "right", "bottom", "top")
# The sides of a channel that its source and drain are on, by its gate's
# direction: the first is where `Finger.sa` is measured to.
_ENDS: dict[Direction, tuple[Side, Side]] = {
    "y": ("left", "right"),
    "x": ("bottom", "top"),
}
# How errors name a side.
_NAMES: dict[Side, str] = {
    "left": "left",
    "right": "right",
    "bottom": "lower side",
    "top": "upper side",
}


def _beside(channel: Rect, side: Side, regions: Sequence[Shape]) -> set[str]:
    """The nets of the diffusion `regions` that touch `channel` on `side`:
    reach its edge there from outside, along a stretch of it."""
    c = channel
    nets: set[str] = set()
    for shape in regions:
        r = shape.rect
        if side in ("left", "right"):
            along = min(r.y1, c.y1) - max(r.y0, c.y0) > 0
            touches = r.x0 < c.x0 <= r.x1 if side == "left" else r.x0 <= c.x1 < r.x1
        else:
            along = min(r.x1, c.x1) - max(r.x0, c.x0) > 0
            touches = r.y0 < c.y0 <= r.y1 if side == "bottom" else r.y0 <= c.y1 < r.y1
        if along and touches:
            nets.add(shape.net)
    return nets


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


def _inside(channel: Rect, well: Rect) -> bool:
    """Whether the centre of `channel` is in `well`."""
    x = (channel.x0 + channel.x1) / 2
    y = (channel.y0 + channel.y1) / 2
    return well.x0 <= x <= well.x1 and well.y0 <= y <= well.y1
