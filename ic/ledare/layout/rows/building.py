"""The rows' shapes: each transistor row drawn by `mos` in its own
coordinates, centred on x = 0 with its sources and drains up
(`build_mos`), and each tap row 1 um wide from x = 0 (`upright`, both);
then turned over for sources and drains down (`turned`, and `facing` for
every row as its declaration turns it) and moved into place (`shifted`).

A row that isn't mirrored is centred on the middle of its diffusion,
rounded down to the grid. A symmetric row is drawn half by half, each from
its own transistors and ending at x = 0, the axis, and the right half is
mirrored (x to -x): the halves' shapes are mirror images, with each half's
own nets, where they share diffusion alike, which they may not where nets
have no image. Where the halves' diffusion doesn't meet at the axis, their
straps nearest it keep `axis_clearance` from it, so that mirror images'
tracks above them can share a height. A row's dummies (`MosRow.dummies`) stand at its
outer ends: both ends of a row that isn't mirrored, and each half's end
away from the axis, so that the halves are still mirror images.

A row's terminals (`mos.Terminal`) are where its straps end at its edges,
on the side of its sources and drains ("sd") or of its gates; turned and
moved with the row, they are where routing goes on from. The tap checks
and stacking need only a tap row's height, which doesn't depend on its
width, so tap rows are drawn across the rows only once those are placed
(see `native.place`).
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Sequence
from dataclasses import replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos, primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.planning import MosRow, Row
from ic.ledare.layout.tech import Tech


def axis_clearance(tech: Tech, matched: bool = False) -> int:
    """How far from the axis the straps of a mirrored row's halves keep,
    where their diffusion doesn't meet at it: far enough for "m2" tracks
    that reach half a via pad past mirror images' straps, x and -x, towards
    the axis to keep the space of "m2" across it, on the grid. A `matched`
    strap's first via1 has its "m2" pad enclose it by the PDK's figure for a
    matched device's cuts (`Tech.matched_enclosure`), as the lowering draws
    it, which reaches further where the figure is the larger."""
    via1 = primitives.via_pad(tech, "m2", "via1", horizontal=True)
    via2 = primitives.via_pad(tech, "m2", "via2", horizontal=True)
    widest = max(via1.width, via2.width)
    if matched and tech.holds_matched_cuts():
        figure = tech.snap_up(tech.matched_enclosure("m2", "via1"))
        widest = max(widest, tech.cut("via1").size_nm + 2 * figure)
    return tech.snap_up(widest // 2 + -(-tech.drawn_space("m2") // 2))


def _mirrored(shapes: list[Shape]) -> list[Shape]:
    out = []
    for shape in shapes:
        r = shape.rect
        out.append(Shape(shape.layer, Rect(-r.x1, r.y0, -r.x0, r.y1), shape.net))
    return out


def _unique(shapes: list[Shape]) -> list[Shape]:
    seen: set[Shape] = set()
    out = []
    for shape in shapes:
        if shape not in seen:
            seen.add(shape)
            out.append(shape)
    return out


def upright(
    tech: Tech, rows: Sequence[Row], single: Collection[str] = ()
) -> list[mos.Row]:
    """Each of `rows` drawn in its own coordinates: transistor rows
    centred on x = 0 with their sources and drains up (`build_mos`), their
    heads on the nets of `single` one cut, and tap rows 1 um wide from
    x = 0."""
    return [
        build_mos(tech, row, single)
        if isinstance(row, MosRow)
        else mos.tap_row(tech, row.kind, row.net, 0, 1000)
        for row in rows
    ]


def build_mos(tech: Tech, row: MosRow, single: Collection[str] = ()) -> mos.Row:
    """A transistor row, centred on x = 0, sources and drains up, its heads
    on the nets of `single` one cut (`mos.mos_row`)."""
    if not row.symmetric:
        built = mos.mos_row(
            tech,
            row.groups,
            dummies=row.dummies,
            single=single,
            marks=row.marks,
            butted=row.butted,
        )
        shift = -tech.snap_down((built.active.x0 + built.active.x1) // 2)
        return shifted(built, shift)
    # Each half from its own devices, the right one mirrored: the halves'
    # shapes are mirror images, with each half's own nets, where they share
    # diffusion alike (they may not where nets have no image). Across the
    # axis, the diffusion is shared if both halves end on one net, and the
    # heads are joined if both end on one gate net with as many groups on
    # their last head: a joined head is symmetric about the axis, so one
    # longer on one side would reach over the other side's other gates.
    last, image_last = row.groups[-1], row.images[-1]
    axis = (
        "shared"
        if last.regions[-1] == image_last.regions[-1] and last.width == image_last.width
        else "gap"
    )
    join = last.mosfet.g == image_last.mosfet.g and (
        _head_run(row.groups, row.marks) == _head_run(row.images, row.marks)
    )
    clearance = axis_clearance(tech, last.matched or image_last.matched)
    halves = []
    for groups in (row.groups, row.images):
        half = mos.mos_row(
            tech,
            groups,
            axis=axis,
            join=join,
            clearance=clearance,
            dummies=row.dummies,
            single=single,
            marks=row.marks,
            butted=row.butted,
        )
        halves.append(shifted(half, -half.end))
    left, right = halves
    shapes = _unique(left.shapes + _mirrored(right.shapes))
    # Each half's nitride poly cut keeps apart from its own mirror image
    # (npc.2); where the halves differ, they may be too close to each other.
    cuts = [s.rect for s in shapes if s.layer == "npc"]
    if (
        len(cuts) == 2
        and not cuts[0].touches(cuts[1])
        and cuts[0].squared_distance(cuts[1]) < tech.space("npc") ** 2
    ):
        shapes = [s for s in shapes if s.layer != "npc"]
        shapes.append(Shape("npc", Rect.bounding(cuts)))
    # A half whose heads hold their two cuts in a row ends higher than one
    # whose heads hold them in two (`mos._head`): its gates' straps reach
    # down to the row's edge all the same, as each half's do to its own.
    bottom = min(left.bottom, right.bottom)
    terminals: list[mos.Terminal] = []
    for t, sign in [
        *((t, 1) for t in left.terminals),
        *((t, -1) for t in right.terminals),
    ]:
        r = t.strap
        x0, x1 = (r.x0, r.x1) if sign == 1 else (-r.x1, -r.x0)
        y0 = bottom if t.side == "gate" else r.y0
        placed = replace(t, strap=Rect(x0, y0, x1, r.y1))
        if placed not in terminals:
            terminals.append(placed)
    fingers: dict[str, int] = defaultdict(int)
    for half in halves:
        for device, count in half.fingers.items():
            fingers[device] += count
    active = Rect(
        min(left.active.x0, -right.active.x1),
        left.active.y0,
        max(left.active.x1, -right.active.x0),
        left.active.y1,
    )
    return mos.Row(
        shapes=shapes,
        terminals=terminals,
        bottom=bottom,
        top=max(left.top, right.top),
        active=active,
        kind=left.kind,
        fingers=dict(fingers),
        dummies=left.dummies + right.dummies,
        butts=[*left.butts, *(Rect(-r.x1, r.y0, -r.x0, r.y1) for r in right.butts)],
    )


def _head_run(groups: Sequence[mos.Group], marks: Sequence[str] = ()) -> int:
    """How many groups at the end of a row share the last one's head: as
    `mos.mos_row` joins them, neighbours that share diffusion, as the marks
    between them say (`mos.shares`), and a gate net."""
    between = list(marks) or [""] * (len(groups) - 1)
    count = 1
    while count < len(groups):
        a, b = groups[-count - 1], groups[-count]
        mark = between[len(groups) - count - 1]
        if not (mos.shares(a, b, mark) and a.mosfet.g == b.mosfet.g):
            break
        count += 1
    return count


def shifted(row: mos.Row, dx: int, dy: int = 0) -> mos.Row:
    """`row` moved by (dx, dy), its coordinates moved and every other field
    kept, a tap's rows of contacts among them."""
    return replace(
        row,
        shapes=[Shape(s.layer, s.rect.moved(dx, dy), s.net) for s in row.shapes],
        terminals=[replace(t, strap=t.strap.moved(dx, dy)) for t in row.terminals],
        bottom=row.bottom + dy,
        top=row.top + dy,
        active=row.active.moved(dx, dy),
        rail=row.rail.moved(dx, dy) if row.rail else None,
        end=row.end + dx,
        butts=[r.moved(dx, dy) for r in row.butts],
    )


def turned(row: mos.Row) -> mos.Row:
    """`row` turned over (y to -y): sources and drains down, every other
    field kept, a tap's rows of contacts among them."""

    def flip(r: Rect) -> Rect:
        return Rect(r.x0, -r.y1, r.x1, -r.y0)

    return replace(
        row,
        shapes=[Shape(s.layer, flip(s.rect), s.net) for s in row.shapes],
        terminals=[replace(t, strap=flip(t.strap)) for t in row.terminals],
        bottom=-row.top,
        top=-row.bottom,
        active=flip(row.active),
        rail=flip(row.rail) if row.rail else None,
        butts=[flip(r) for r in row.butts],
    )


def facing(rows: Sequence[Row], drawn: Sequence[mos.Row]) -> list[mos.Row]:
    """`rows` as `drawn` upright, each transistor row whose sources and
    drains face down turned over (`turned`)."""
    return [
        turned(r) if isinstance(row, MosRow) and not row.up else r
        for row, r in zip(rows, drawn, strict=True)
    ]


def gathered(dummies: Sequence[circuit_pb2.Mosfet]) -> tuple[circuit_pb2.Mosfet, ...]:
    """`dummies`, those on one set of nets and of one size as one MOSFET
    with their fingers added up, in the order of their nets and sizes."""
    found: dict[tuple[object, ...], circuit_pb2.Mosfet] = {}
    for m in dummies:
        key = (
            m.d,
            m.g,
            m.s,
            m.b,
            m.cell,
            m.device_class,
            m.polarity,
            m.finger_width_nm,
            m.length_nm,
        )
        if key in found:
            found[key].fingers += m.fingers
        else:
            found[key] = circuit_pb2.Mosfet()
            found[key].CopyFrom(m)
    return tuple(found[key] for key in sorted(found, key=str))
