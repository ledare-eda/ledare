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
report lists without a finding."""

from __future__ import annotations

import dataclasses
import math
from collections.abc import Callable, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, GuardRingStatement, Nets, Shape, TapRowRecord
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect, covered, encloses
from ledare.layout.tech import Tech, TechError
from ledare.pdk import signoff_pb2
from ledare.signoff import report_pb2

HAZARD = "guard_rings"

# What `widths` says of a side with no m1 over its tap along part of its
# span, in place of where the room is.
MISSING = "missing"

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
    rules. The rings of a subcell that the cell's drawing flattened
    (`Cell.subcells`) are read in its frame, with the cell's shapes there,
    within its box, by its tap rows, and named by its path, `<path>/<ring>`
    (stick_format.md, "Subcells")."""
    if hazard.WhichOneof("answer") != "limits" or not held(cell):
        return []
    shapes = flat(cell, package)
    out = _findings(
        tech, hazard, cell.guard_rings, shapes, cell.bbox, cell.tap_rows, ""
    )
    for scope in cell.subcells:
        if not scope.guard_rings:
            continue
        back = scope.transform.inverse()
        own = [dataclasses.replace(s, rect=back.rect(s.rect)) for s in shapes]
        out += _findings(
            tech,
            hazard,
            scope.guard_rings,
            own,
            scope.box,
            scope.tap_rows,
            f"{scope.path}/",
        )
    return out


def _findings(
    tech: Tech,
    hazard: signoff_pb2.GuardRings,
    rings: Sequence[GuardRingStatement],
    shapes: Sequence[Shape],
    bound: Rect,
    tap_rows: Sequence[TapRowRecord],
    prefix: str,
) -> list[report_pb2.SignoffFinding]:
    """`findings` of `rings`, among `shapes`, within `bound`, by their tap
    rows, `tap_rows`, each named after `prefix`, in one frame."""
    out: list[report_pb2.SignoffFinding] = []
    for ring in rings:
        name = f"{prefix}{ring.name}"
        for side, drawn, fit in contacts(tech, ring, shapes):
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
        if not closed(ring, shapes):
            out.append(
                _finding(
                    hazard,
                    f"{name}: metal",
                    f"its m1 on {ring.net} isn't closed around its rows; "
                    f"{hazard.limits.contacts} asks for its metal at its widest",
                )
            )
        for side, where in widths(tech, ring, shapes, bound, tap_rows):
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
        for side, where in rooms(tech, ring, shapes, bound):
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
        dataclasses.replace(shape, net=nets.net(path, shape.net))
        if shape.net
        else shape
        for path, shape in cell.flat()
    ]


def held(cell: Cell) -> int:
    """How many rings of the block the check holds: its own, and those of
    the subcells that its drawing flattened."""
    return len(cell.guard_rings) + sum(len(s.guard_rings) for s in cell.subcells)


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
    width = tech.width("m1")
    space = tech.layer("m1").min_space_nm
    own = [s.rect for s in shapes if s.layer == "m1" and s.net == ring.net]
    others = [s.rect for s in shapes if s.layer == "m1" and s.net != ring.net]
    out: list[tuple[str, str]] = []
    for side, tap in ring.sides().items():
        horizontal = side in ("top", "bottom")
        bands = metal(tap, horizontal, own, footprints(ring, side, tap_rows))
        if bands is None:
            out.append((side, MISSING))
            continue
        outward = {"top": 1, "bottom": -1, "left": -1, "right": 1}[side]
        found = [
            where
            for sign, where in ((outward, "beyond"), (-outward, "within"))
            if any(
                (band.width if horizontal else band.height) >= width
                and _room_for_metal(
                    _strip(band, horizontal, sign, width), bound, others, space
                )
                for band in bands
            )
        ]
        if found:
            out.append((side, " and ".join(found)))
    return out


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
    span, each with its band, the widest across that overlaps the tap
    (`_sections`), but along it `outside`, the ring's own other sides'
    footprints (`footprints`), so that a rail whose sections stand at
    different heights, or whose metal is wider along part of it, is held
    stretch by stretch; None where a stretch has no m1 over the tap. A
    feed of the ring's net that runs on past the span is no wider a rail
    there; one that crosses it is a stretch of its own, whose band is the
    feed's, held as any other."""
    if horizontal:
        clipped = [
            Rect(max(r.x0, tap.x0), r.y0, min(r.x1, tap.x1), r.y1)
            for r in own
            if r.x0 < tap.x1 and tap.x0 < r.x1
        ]
    else:
        clipped = [
            Rect(r.x0, max(r.y0, tap.y0), r.x1, min(r.y1, tap.y1))
            for r in own
            if r.y0 < tap.y1 and tap.y0 < r.y1
        ]
    return _sections(tap, horizontal, clipped, outside)


def _widest(
    edges: Sequence[int],
    holds: Callable[[int, int], bool],
    low: int,
    high: int,
) -> tuple[int, int] | None:
    """The widest band across, between two of `edges`, that `holds` says
    the metal covers and that overlaps the tap from `low` to `high` across;
    None where none does."""
    bands: list[tuple[int, int]] = []
    for lo, hi in zip(edges, edges[1:]):
        if not holds(lo, hi):
            continue
        if bands and bands[-1][1] == lo:
            bands[-1] = (bands[-1][0], hi)
        else:
            bands.append((lo, hi))
    over = [(lo, hi) for lo, hi in bands if lo < high and low < hi]
    if not over:
        return None
    return max(over, key=lambda band: band[1] - band[0])


def _sections(
    tap: Rect,
    horizontal: bool,
    clipped: Sequence[Rect],
    outside: Sequence[tuple[int, int]] = (),
) -> list[Rect] | None:
    """The stretches of a ring side's metal, `clipped` to its tap's span:
    the side sliced at the metal's edges along it, and at `outside`'s, into
    the most stretches over each of which one band across, the widest that
    overlaps the tap, covers it, each the band over its stretch, every one
    but those within `outside`; a widening, a jog or a feed across the rail
    as much a stretch as any other. None where a stretch has no metal over
    the tap."""

    def along(r: Rect) -> tuple[int, int]:
        return (r.x0, r.x1) if horizontal else (r.y0, r.y1)

    def across(r: Rect) -> tuple[int, int]:
        return (r.y0, r.y1) if horizontal else (r.x0, r.x1)

    start, end = along(tap)
    low, high = across(tap)
    edges_along = {e for r in clipped for e in along(r)} | {
        e for span in outside for e in span
    }
    stops = sorted({start, end} | {max(start, min(end, e)) for e in edges_along})
    runs: list[tuple[int, int, tuple[int, int]]] = []
    for a, b in zip(stops, stops[1:]):
        if a == b or any(lo <= a and b <= hi for lo, hi in outside):
            continue
        over = [r for r in clipped if along(r)[0] <= a and b <= along(r)[1]]
        edges = sorted({e for r in over for e in across(r)})

        def holds(lo: int, hi: int, over: Sequence[Rect] = over) -> bool:
            return any(across(r)[0] <= lo and hi <= across(r)[1] for r in over)

        band = _widest(edges, holds, low, high)
        if band is None:
            return None
        if runs and runs[-1][2] == band and runs[-1][1] == a:
            runs[-1] = (runs[-1][0], b, band)
        else:
            runs.append((a, b, band))
    return [
        Rect(a, lo, b, hi) if horizontal else Rect(lo, a, hi, b)
        for a, b, (lo, hi) in runs
    ]


def _room_for_metal(
    strip: Rect, bound: Rect, others: Sequence[Rect], space: int
) -> bool:
    """Whether m1 at `strip` stands within the cell's extent `bound` and
    keeps `space` from every other net's m1, `others`."""
    return _inside(strip, bound) and all(r.distance(strip) >= space for r in others)


def _inside(rect: Rect, bound: Rect) -> bool:
    return (
        bound.x0 <= rect.x0
        and rect.x1 <= bound.x1
        and bound.y0 <= rect.y0
        and rect.y1 <= bound.y1
    )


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
    if not _inside(strip, bound):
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
        return covered(strip.grown(reach), wells)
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
