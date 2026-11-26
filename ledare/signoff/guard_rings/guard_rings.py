"""The guard rings' check of a finished cell: each guard ring that the
block states (`ring`, which the cell records, cell.proto's `GuardRing`),
against GF180MCU's 14.3.4 items 4 and 5, "Maximize the number of contacts
and metal width in all guard rings" and "Widen the widths of guard rings if
found emptier space after the complete block layout", in the sign-off
report's findings. Both are guidelines without a figure, which the check
reads as:

- item 4: each of the ring's sides, its top and bottom tap rows' taps and
  its columns' between them, holds as many contacts as fit in it
  (`primitives.cuts`, the descriptor's largest array, as the rows draw a
  tap's): a tap row's within the tap's enclosure of a contact, a column's
  within it across and, along it, from a contact's space beyond one tap
  row's contacts on the ring's net to a contact's space short of the
  next's, the array's space, both ways and there, where the column's rows
  are as many as an array counts (`primitives.ring_space`, GF180MCU's
  CO.2b), as the rows draw them (rows/rings.rs's `contact_span`); the ring's
  metal, its taps' top strap, `m1`, on its net, is closed around the
  rows within it, no gap even at a corner's point; and each side's metal,
  each stretch's band of its m1 along the side (`metal`), every stretch
  but where the ring's own other sides cross it (`footprints`), a
  widening, a jog and a feed of its net across it among them, is as wide
  as the finished cell leaves room for: no strip of m1's least width
  beside it, outwards or inwards, as long as the stretch, within the
  cell's extent, keeps m1's space from other nets' (`widths`); a side
  with no m1 over its tap along part of its span is a finding of its
  width too, as the check can't hold it;
- item 5: no side has room beside it in the finished cell, outwards or
  inwards, for another row of contacts: a strip a contact and its space
  wide, within the cell's extent, whose tap would keep the PDK's spaces
  from the other shapes, its implant's reach from diffusion of either
  implant, its well's from an n-well, or, of a well's ring, its n-well's
  enclosure, and whose `m1` keeps its space from other nets'.

It holds the block's own rings, those that its cell records, as a placed
block's are its own layout's, which its own sign-off holds. That a block
rings its rows is its choice (decisions/rows.md, "A block states a guard
ring around rows, ..."): GF180MCU's DFM.9 ranks a ring best of a device's
taps and avoids only a single tap, which the rows' tap rows never draw, so
a row without a ring is no finding. An item is the ring and what falls
short: "pair_ring: left contacts", "pair_ring: metal", "pair_ring: top
width", "pair_ring: top room". A side's contacts' finding has the
contacts as its value and those that fit as its least (`at_least`), the
ratio of the latter to the former; the metal's, a width's and a room's,
whose rules state no figure, value, limit and ratio 0, their `context`
saying what. The descriptor's answer
says whether it runs: by its rules (`limits`); one that is unchecked the
report lists without a finding.

The check is the crate `guard_rings`' (guard_rings.rs), which this module
calls through the sign-off report's extension, `ledare.signoff._report`
(proposals/layout_in_rust.md, step 15d), with the cell's shapes, flat, each
net as the cell's `Nets` name it, a frame of them for the cell's rings and one for each
flattened subcell's (`_report.GuardRingFrame`), each ring's checks asked
in turn and its findings worded between them, as the Python checked and
worded them; the names cross as their text's "surrogatepass" bytes. The
crate asks the PDK's rules, and how many contacts fit in a region, where
the Python first asked for them (`_Pdk`), of `Tech` and `primitives.cuts`
as the Python read them, and a rectangle that the crate refuses, as the
Python's `Rect` refused it, is made again so that it raises its own
error. The sign-off program reads the check of the cells read of their
message in Rust, through `signoff_cells` (signoff/cells/rings.rs, step 15g5), which asks the
rules of the descriptor's own; this module's Python inputs stay for its
tests until step 15j moves them."""

from __future__ import annotations

import math
from collections.abc import Iterable, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, GuardRingStatement, Nets, Shape, TapRowRecord
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech, TechError
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect

HAZARD = "guard_rings"

# What `widths` says of a side with no m1 over its tap along part of its
# span, in place of where the room is.
MISSING = "missing"

_Box = tuple[int, int, int, int]
_Ring = tuple[bytes, bool, _Box, _Box, _Box, _Box, int]


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: signoff_pb2.GuardRings,
) -> list[report_pb2.SignoffFinding]:
    """The guard rings' findings of finished `cell`, whose circuit is
    `package`, on the PDK of `tech`: each stated ring's sides short of the
    contacts that fit, its metal open, and its sides with room for another
    row of contacts; none where the PDK doesn't answer the hazard by its
    rules. The rings of a subcell that the cell's drawing flattened
    (`Cell.subcells`) are read in its frame, with the cell's shapes there,
    within its box, by its tap rows, and named by its path, `<path>/<ring>`
    (stick_format.md, "Subcells")."""
    if hazard.WhichOneof("answer") != "limits" or not held(cell):
        return []
    shapes = _shapes(flat(cell, package))
    pdk = _Pdk(tech)
    frame = _report.GuardRingFrame(shapes, rect(cell.bbox), _rows(cell.tap_rows))
    out = _findings(tech, pdk, hazard, cell.guard_rings, frame, "")
    for scope in cell.subcells:
        if not scope.guard_rings:
            continue
        placed = scope.transform
        frame = _report.GuardRingFrame(
            shapes,
            rect(scope.box),
            _rows(scope.tap_rows),
            (placed.x, placed.y, placed.rotation, placed.mirror),
        )
        out += _findings(tech, pdk, hazard, scope.guard_rings, frame, f"{scope.path}/")
    return out


def _findings(
    tech: Tech,
    pdk: _Pdk,
    hazard: signoff_pb2.GuardRings,
    rings: Sequence[GuardRingStatement],
    frame: _report.GuardRingFrame,
    prefix: str,
) -> list[report_pb2.SignoffFinding]:
    """`findings` of `rings`, of the shapes of `frame`, each named after
    `prefix`, each check's findings worded as it gives them."""
    out: list[report_pb2.SignoffFinding] = []
    for ring in rings:
        name = f"{prefix}{ring.name}"
        held = _ring(ring)
        for side, drawn, fit in frame.contacts(held, pdk):
            if drawn < fit:
                out.append(
                    _finding(
                        hazard,
                        f"{name}: {side} contacts",
                        f"its {side} side holds {drawn} contacts where {fit} fit; "
                        f"{hazard.limits.contacts} asks for as many as fit",
                        value=drawn,
                        limit=fit,
                    )
                )
        if not frame.closed(held):
            out.append(
                _finding(
                    hazard,
                    f"{name}: metal",
                    f"its m1 on {ring.net} isn't closed around its rows; "
                    f"{hazard.limits.contacts} asks for its metal at its widest",
                )
            )
        for side, where in frame.widths(held, pdk):
            said = (
                f"its {side} side's m1 doesn't run over its tap along its whole "
                "span, so its width can't be held"
                if where == MISSING
                else f"the cell leaves room {where} its {side} side's m1 for a "
                f"strip of m1's least width, {tech.width('m1') / 1000:g} um"
            )
            out.append(
                _finding(
                    hazard,
                    f"{name}: {side} width",
                    f"{said}; {hazard.limits.contacts} asks for its metal at its "
                    "widest",
                )
            )
        for side, where in frame.rooms(held, pdk):
            out.append(
                _finding(
                    hazard,
                    f"{name}: {side} room",
                    f"the cell leaves room {where} its {side} side for another "
                    f"row of contacts; {hazard.limits.room} asks for a ring "
                    "widened where the layout leaves room",
                )
            )
    return out


def flat(cell: Cell, package: circuit_pb2.Package) -> list[Shape]:
    """`cell`'s shapes, its placed blocks' too, each on its net as the
    cell names it (`cell.Nets`): a placed block's port by the net that its
    instance joins it to, its other nets by their path, so that a child's
    own `vss`, joined to the parent's `vssa`, isn't the parent's `vss`."""
    nets = Nets(cell, package)
    return [
        shape.replace(net=nets.net(path, shape.net)) if shape.net else shape
        for path, shape in cell.flat()
    ]


def held(cell: Cell) -> int:
    """How many rings of the block the check holds: its own, and those of
    the subcells that its drawing flattened."""
    return len(cell.guard_rings) + sum(len(s.guard_rings) for s in cell.subcells)


def _text(name: str) -> bytes:
    return name.encode("utf-8", "surrogatepass")


def _shapes(shapes: Iterable[Shape]) -> list[tuple[bytes, _Box, bytes]]:
    return [(_text(s.layer), rect(s.rect), _text(s.net)) for s in shapes]


def _ring(ring: GuardRingStatement) -> _Ring:
    return (
        _text(ring.net),
        ring.well,
        rect(ring.top),
        rect(ring.bottom),
        rect(ring.left),
        rect(ring.right),
        ring.contact_rows,
    )


def _rows(tap_rows: Sequence[TapRowRecord]) -> list[tuple[_Box, int]]:
    """`tap_rows`, each its tap and its rail's height, as the crate reads
    them: a height within 2^120, past which a rail's footprint runs past
    every edge of 64 bits, or no further than its tap, either way as the
    height's own, so that the metal that the crate reads of it is the
    same (`footprints` holds the height as it is)."""
    bound = 1 << 120
    return [
        (rect(row.tap), max(-bound, min(bound, row.rail_height))) for row in tap_rows
    ]


class _Pdk:
    """The PDK as the crate asks it, where the Python first asked: a rule's
    values by its name, of `tech`, and how many contacts fit in a region,
    as `primitives.cuts` counts them, each raising as the Python raised."""

    def __init__(self, tech: Tech) -> None:
        self.tech = tech

    def rule(self, name: str) -> list[int]:
        tech = self.tech
        if name == "enclosure tap contact":
            e = tech.enclosure("tap", "contact")
            return [e.ends, e.sides]
        if name == "cut contact":
            c = tech.cut("contact")
            return [c.size_nm, c.space_nm]
        if name.startswith("ring space "):
            space = primitives.ring_space(tech, int(name.rsplit(" ", 1)[1]))
            return [] if space is None else [space]
        if name.startswith("ring gap "):
            return [primitives.ring_gap(tech, int(name.rsplit(" ", 1)[1]))]
        if name == "width m1":
            return [tech.width("m1")]
        if name == "space m1":
            return [tech.layer("m1").min_space_nm]
        if name.startswith("enclosure "):
            _, layer, other = name.split(" ")
            return [tech.enclosure(layer, other).sides]
        if name.startswith("space "):
            _, a, b = name.split(" ")
            return [_space(tech, a, b)]
        raise KeyError(name)

    def fit(self, region: _Box, space: int | None) -> int:
        return _fit(self.tech, Rect(*region), space)


def _fit(tech: Tech, region: Rect, space: int | None = None) -> int:
    """How many contacts fit in `region`: the descriptor's largest array,
    or, given `space`, the most that keep it both ways, as a guard ring's
    column keeps an array's (`primitives.ring_space`)."""
    if region.x1 - region.x0 <= 0 or region.y1 - region.y0 <= 0:
        return 0
    return len(primitives.cuts(tech, "contact", region, "", space))


def contacts(
    tech: Tech, ring: GuardRingStatement, shapes: Sequence[Shape]
) -> list[tuple[str, int, int]]:
    """Each of `ring`'s sides, by side, with the contacts that it holds and
    those that fit in it, of the cell's `shapes`."""
    frame = _report.GuardRingFrame(_shapes(shapes), (0, 0, 1, 1), [])
    return frame.contacts(_ring(ring), _Pdk(tech))


def closed(ring: GuardRingStatement, shapes: Sequence[Shape]) -> bool:
    """Whether `ring`'s m1 on its net, of the cell's `shapes`, is closed
    around the rows within it, its sides' inside."""
    frame = _report.GuardRingFrame(_shapes(shapes), (0, 0, 1, 1), [])
    return frame.closed(_ring(ring))


def widths(
    tech: Tech,
    ring: GuardRingStatement,
    shapes: Sequence[Shape],
    bound: Rect,
    tap_rows: Sequence[TapRowRecord] = (),
) -> list[tuple[str, str]]:
    """Each of `ring`'s sides beside whose metal the cell, of `shapes` within
    `bound`, leaves room for a strip of m1 of its least width, by side, with
    where: "beyond", "within", or "beyond and within"; or `MISSING`, where
    the side has no m1 over its tap along part of its span. A side's metal
    is its bands of the ring's net's m1 over the side's span, one or each
    section's (`metal`), but where the ring's own other sides cross it, its
    columns over a tap row's span and the rails of its net's tap rows that
    the cell records over a column's (`footprints`); a strip runs beside a
    band as long as it, at least m1's least width, and has room where it
    stands within the cell's extent and keeps m1's space from every other
    net's."""
    frame = _report.GuardRingFrame(_shapes(shapes), rect(bound), _rows(tap_rows))
    return frame.widths(_ring(ring), _Pdk(tech))


def footprints(
    ring: GuardRingStatement, side: str, tap_rows: Sequence[TapRowRecord]
) -> list[tuple[int, int]]:
    """Where along `ring`'s `side` the ring's own other sides cross it,
    whose metal runs on across it and is no stretch of the side's: of a
    top or a bottom, its columns' taps; of a left or a right, the rails of
    its net's tap rows that span it, of the tap rows that the cell records,
    `tap_rows`, each centred on its tap as the rows draw it, and at least
    its tap."""
    if side in ("top", "bottom"):
        return [(ring.left.x0, ring.left.x1), (ring.right.x0, ring.right.x1)]
    column = ring.sides()[side]
    out: list[tuple[int, int]] = []
    for row in tap_rows:
        tap = row.tap
        if tap.x0 <= column.x0 and column.x1 <= tap.x1:
            half = -(-row.rail_height // 2)
            middle = (tap.y0 + tap.y1) // 2
            out.append((min(tap.y0, middle - half), max(tap.y1, middle + half)))
    return out


def metal(
    tap: Rect,
    horizontal: bool,
    own: Sequence[Rect],
    outside: Sequence[tuple[int, int]] = (),
) -> list[Rect] | None:
    """A ring side's metal, its bands along it: the span of its tap `tap`
    sliced into stretches of the ring's net's m1, `own`, clipped to the
    span, each with its band, the widest across that overlaps the tap, but
    along it `outside`, the ring's own other sides' footprints
    (`footprints`), so that a rail whose sections stand at different
    heights, or whose metal is wider along part of it, is held stretch by
    stretch; None where a stretch has no m1 over the tap. A feed of the
    ring's net that runs on past the span is no wider a rail there; one
    that crosses it is a stretch of its own, whose band is the feed's, held
    as any other."""
    found = _report.guard_ring_metal(
        rect(tap), horizontal, [rect(r) for r in own], list(outside)
    )
    return None if found is None else [Rect(*band) for band in found]


def rooms(
    tech: Tech, ring: GuardRingStatement, shapes: Sequence[Shape], bound: Rect
) -> list[tuple[str, str]]:
    """Each of `ring`'s sides beside which the cell, of `shapes` within
    `bound`, leaves room for another row of contacts, by side, with where:
    "beyond" or "within"."""
    frame = _report.GuardRingFrame(_shapes(shapes), rect(bound), [])
    return frame.rooms(_ring(ring), _Pdk(tech))


def _space(tech: Tech, a: str, b: str) -> int:
    """The space that the PDK keeps between layers `a` and `b`, either way
    round, of one layer its least space; 0 where it states none."""
    if a == b:
        return tech.layer(a).min_space_nm
    for layer, other in ((a, b), (b, a)):
        try:
            return tech.space(layer, other)
        except TechError:
            pass
    return 0


def _finding(
    hazard: signoff_pb2.GuardRings,
    item: str,
    context: str,
    *,
    value: int = 0,
    limit: int = 0,
) -> report_pb2.SignoffFinding:
    finding = report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=item,
        source=hazard.source,
        guideline=hazard.guideline,
        context=context,
    )
    if limit:
        finding.value = value
        finding.limit = limit
        finding.at_least = True
        finding.ratio = limit / value if value else math.inf
        finding.unit = "contacts"
    return finding
