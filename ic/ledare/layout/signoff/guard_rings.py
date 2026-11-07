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
  CO.2b), as the rows draw them (`rings.contact_span`); and the ring's
  metal, its taps' top strap, `m1`, on its net, is closed around the
  rows within it, no gap even at a corner's point;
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
room". A side's contacts' finding has the contacts as its value and those
that fit as its least (`at_least`), the ratio of the latter to the
former; the metal's and a room's, whose rules state no figure, value,
limit and ratio 0, their `context` saying what. The descriptor's answer
says whether it runs: by its rules (`limits`); one that is unchecked the
report lists without a finding."""

from __future__ import annotations

import dataclasses
import math
from collections.abc import Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Cell, GuardRingStatement, Nets, Shape
from ic.ledare.layout.geometry import Rect, encloses
from ic.ledare.layout.signoff import report_pb2
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import signoff_pb2

HAZARD = "guard_rings"

# The layers of diffusion, and of the conductors that a widened tap or its
# metal keeps a space from.
_ACTIVE = ("diff", "tap")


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
    rules."""
    if hazard.WhichOneof("answer") != "limits" or not cell.guard_rings:
        return []
    shapes = flat(cell, package)
    bound = cell.bbox
    out: list[report_pb2.SignoffFinding] = []
    for ring in cell.guard_rings:
        for side, drawn, fit in contacts(tech, ring, shapes):
            if drawn < fit:
                out.append(
                    _finding(
                        hazard,
                        f"{ring.name}: {side} contacts",
                        f"its {side} side holds {drawn} contacts where {fit} fit; "
                        f"{hazard.limits.contacts} asks for as many as fit",
                        value=drawn,
                        limit=fit,
                    )
                )
        if not closed(ring, shapes):
            out.append(
                _finding(
                    hazard,
                    f"{ring.name}: metal",
                    f"its m1 on {ring.net} isn't closed around its rows; "
                    f"{hazard.limits.contacts} asks for its metal at its widest",
                )
            )
        for side, where in rooms(tech, ring, shapes, bound):
            out.append(
                _finding(
                    hazard,
                    f"{ring.name}: {side} room",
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
        dataclasses.replace(shape, net=nets.net(path, shape.net))
        if shape.net
        else shape
        for path, shape in cell.flat()
    ]


def held(cell: Cell) -> int:
    """How many rings of the block the check holds."""
    return len(cell.guard_rings)


def contacts(
    tech: Tech, ring: GuardRingStatement, shapes: Sequence[Shape]
) -> list[tuple[str, int, int]]:
    """Each of `ring`'s sides, by side, with the contacts that it holds and
    those that fit in it, of the cell's `shapes`."""
    cuts = [s.rect for s in shapes if s.layer == "contact" and s.net == ring.net]
    enclosure = tech.enclosure("tap", "contact")
    out: list[tuple[str, int, int]] = []
    for side in ("top", "bottom"):
        tap = ring.sides()[side]
        region = Rect(
            tap.x0 + enclosure.ends,
            tap.y0 + enclosure.sides,
            tap.x1 - enclosure.ends,
            tap.y1 - enclosure.sides,
        )
        out.append((side, _within(cuts, tap), _fit(tech, region)))
    # A column's spans, between the tap rows on the ring's net that cross
    # it, bottom up: its tap rows' and those within it.
    for side in ("left", "right"):
        column = ring.sides()[side]
        rows = sorted(
            (
                s.rect
                for s in shapes
                if s.layer == "tap"
                and s.net == ring.net
                and s.rect.x0 <= column.x0
                and column.x1 <= s.rect.x1
                and s.rect.width > column.width
                and ring.bottom.y0 <= s.rect.y0
                and s.rect.y1 <= ring.top.y1
            ),
            key=lambda r: r.y0,
        )
        drawn = fit = 0
        for lower, upper in zip(rows, rows[1:]):
            below = [c for c in cuts if _centre_in(c, lower)]
            above = [c for c in cuts if _centre_in(c, upper)]
            if not below or not above:
                continue
            arrayed = primitives.ring_space(tech, ring.contact_rows)
            space = primitives.ring_gap(tech, ring.contact_rows)
            lo = max(c.y1 for c in below) + space
            hi = min(c.y0 for c in above) - space
            region = Rect(
                column.x0 + enclosure.sides, lo, column.x1 - enclosure.sides, hi
            )
            if region.y1 - region.y0 >= tech.cut("contact").size_nm:
                fit += _fit(tech, region, arrayed)
            drawn += _within(
                cuts,
                Rect(
                    column.x0,
                    max(c.y1 for c in below),
                    column.x1,
                    min(c.y0 for c in above),
                ),
            )
        out.append((side, drawn, fit))
    return out


def closed(ring: GuardRingStatement, shapes: Sequence[Shape]) -> bool:
    """Whether `ring`'s m1 on its net, of the cell's `shapes`, is closed
    around the rows within it, its sides' inside."""
    inside = Rect(ring.left.x1, ring.bottom.y1, ring.right.x0, ring.top.y0)
    metal = [
        s.rect
        for s in shapes
        if s.layer == "m1" and s.net == ring.net and s.rect.overlaps(_bound(ring))
    ]
    return encloses(metal, inside)


def rooms(
    tech: Tech, ring: GuardRingStatement, shapes: Sequence[Shape], bound: Rect
) -> list[tuple[str, str]]:
    """Each of `ring`'s sides beside which the cell, of `shapes` within
    `bound`, leaves room for another row of contacts, by side, with where:
    "beyond" or "within"."""
    cut = tech.cut("contact")
    pitch = cut.size_nm + cut.space_nm
    out: list[tuple[str, str]] = []
    for side, tap in ring.sides().items():
        horizontal = side in ("top", "bottom")
        outward = {"top": 1, "bottom": -1, "left": -1, "right": 1}[side]
        for sign, where in ((outward, "beyond"), (-outward, "within")):
            strip = _strip(tap, horizontal, sign, pitch)
            if _room(tech, ring, strip, shapes, bound):
                out.append((side, where))
    return out


def _strip(tap: Rect, horizontal: bool, sign: int, pitch: int) -> Rect:
    """The strip `pitch` wide beside `tap`, on the side that `sign` says,
    up or right for 1, along it."""
    if horizontal:
        return (
            Rect(tap.x0, tap.y1, tap.x1, tap.y1 + pitch)
            if sign > 0
            else Rect(tap.x0, tap.y0 - pitch, tap.x1, tap.y0)
        )
    return (
        Rect(tap.x1, tap.y0, tap.x1 + pitch, tap.y1)
        if sign > 0
        else Rect(tap.x0 - pitch, tap.y0, tap.x0, tap.y1)
    )


def _room(
    tech: Tech,
    ring: GuardRingStatement,
    strip: Rect,
    shapes: Sequence[Shape],
    bound: Rect,
) -> bool:
    """Whether `strip`, as more of `ring`'s tap and its metal, stands
    within the cell's extent `bound` and keeps the PDK's spaces from the
    cell's other `shapes` (see the module's docstring)."""
    if not (
        bound.x0 <= strip.x0
        and strip.x1 <= bound.x1
        and bound.y0 <= strip.y0
        and strip.y1 <= bound.y1
    ):
        return False
    implants = (
        tech.enclosure("nplus", "diff").sides + tech.enclosure("pplus", "tap").sides
    )
    wells: list[Rect] = []
    for s in shapes:
        layer = s.layer
        if layer == "nwell":
            wells.append(s.rect)
            continue
        own = s.net == ring.net and layer != "diff"
        if own:
            continue
        need = 0
        if layer in _ACTIVE or layer == "poly":
            need = _space(tech, "tap", layer)
            if layer == "diff":
                need = max(need, implants)
        elif layer == "m1":
            need = tech.layer("m1").min_space_nm
        if need and s.rect.distance(strip) < need:
            return False
    if ring.well:
        reach = tech.enclosure("nwell", "tap").sides
        return _covered(strip.grown(reach), wells)
    space = _space(tech, "nwell", "tap")
    return all(w.distance(strip) >= space for w in wells)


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


def _covered(target: Rect, rects: Sequence[Rect]) -> bool:
    """Whether the union of `rects` covers `target`."""
    held = [r for r in rects if r.overlaps(target)]
    edges = sorted(
        {target.x0, target.x1}
        | {max(target.x0, min(target.x1, x)) for r in held for x in (r.x0, r.x1)}
    )
    for x0, x1 in zip(edges, edges[1:]):
        cursor = target.y0
        for low, high in sorted(
            (r.y0, r.y1) for r in held if r.x0 <= x0 and x1 <= r.x1
        ):
            if low > cursor:
                break
            cursor = max(cursor, high)
        if cursor < target.y1:
            return False
    return True


def _bound(ring: GuardRingStatement) -> Rect:
    return Rect.bounding(ring.sides().values())


def _fit(tech: Tech, region: Rect, space: int | None = None) -> int:
    """How many contacts fit in `region`: the descriptor's largest array,
    or, given `space`, the most that keep it both ways, as a guard ring's
    column keeps an array's (`primitives.ring_space`)."""
    if region.x1 - region.x0 <= 0 or region.y1 - region.y0 <= 0:
        return 0
    return len(primitives.cuts(tech, "contact", region, "", space))


def _centre_in(rect: Rect, area: Rect) -> bool:
    return area.x0 < rect.cx < area.x1 and area.y0 < rect.cy < area.y1


def _within(cuts: Sequence[Rect], area: Rect) -> int:
    return sum(1 for c in cuts if _centre_in(c, area))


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
