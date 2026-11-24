"""The row of diffusion that a PDK asks for between a large marker that
keeps the diffusion fill out and a transistor's channel (decisions/rows.md,
"A channel near a large fill-excluding marker needs a substrate tie row
between them, ..."): GF180MCU's DCF.8b of RES_MK and DCF.11b of NDMY,
"There must be at least one row of dummy COMP (or substrate tie) between"
the marker "and the transistor channel active if" the marker's "both side
(x and y) dimensions are greater than" 80 um (`LayoutRules.
intervening_rows`, `InterveningRows` in ledare/pdk/pdk.proto).

`unprotected` holds a finished cell to the rule as the DRC package's own
deck reads it (drc/gf180mcuD/sections/dummy_rows.drc), flat, whoever
drew the marker, the channel or the row, so that `Layout.finish` refuses
what the deck would find, naming the tap row that answers it, before the
DRC test does:

- a region of a layer is its shapes merged as KLayout merges them,
  shapes that touch at a corner alone joined (`_merged`), which isn't
  how Ledare's connectivity joins conductors (`regions`);
- a marker is a region of its layer, which needs a row where its
  bounding box is larger than the figure both ways;
- a channel is a region of diffusion under poly, a tap's diffusion among
  the diffusion as GF180MCU's COMP is both, but for one that touches a
  resistor's marker or body; its active, the region of diffusion that
  holds it, needs a row where an edge of it faces one of the marker's
  nearer than the fill's reach, DCF.1a's 20 um, as the deck's
  `separation` finds them (`separation`): parallel edges on the outer
  sides of each other, by their Euclidean distance, so that diffusion
  wholly inside the marker needs none, and further off the foundry's fill
  draws the row (the package's reading);
- a row is a contacted substrate tie: diffusion under the p implant, of
  a region that a contact touches, outside the n-wells; the corridor
  between the marker's box and the channel's, across the larger of their
  gaps in x and in y, as wide as the channel's side and `gap_nm` past
  each end, its corners sorted where the channel stands inside the
  marker's box, as `RBA::Box` sorts them, must hold rows that cover the
  channel's side from end to end, the first reaching its near end, with
  gaps of at most `gap_nm`, DCF.2a's space between the fill's squares.

Ledare draws no dummy COMP, so its rows are taps: a tap row of the
substrate's net, which spans the rows (`tap`), a resistor row's tap, a
butted tap. The figures are the descriptor's; a PDK that asks for no such
row leaves `intervening_rows` unset, and the check holds nothing.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk_pb2

# The layers of the cell's diffusion, its transistors' and its taps', the
# poly over it, the p implant, the contacts, the n-wells and a resistor's
# body, as every descriptor names them.
_DIFFUSION = ("diff", "tap")
_POLY = "poly"
_P_IMPLANT = "pplus"
_CONTACT = "contact"
_NWELL = "nwell"
_RESISTOR = ("res_mk", "resistor")


@dataclass(frozen=True)
class Marker:
    """A connected region of a marker layer: its rectangles, its bounding
    box, its layer and the rule that asks for a row beside it."""

    rects: tuple[Rect, ...]
    box: Rect
    layer: str
    rule: str


def _intersection(a: Rect, b: Rect) -> Rect | None:
    """Where `a` and `b` share area, or None."""
    if not a.overlaps(b):
        return None
    return Rect(max(a.x0, b.x0), max(a.y0, b.y0), min(a.x1, b.x1), min(a.y1, b.y1))


def _minus(rect: Rect, cut: Rect) -> list[Rect]:
    """What of `rect` `cut` leaves, as up to four rectangles."""
    if not rect.overlaps(cut):
        return [rect]
    left: list[Rect] = []
    if rect.x0 < cut.x0:
        left.append(Rect(rect.x0, rect.y0, cut.x0, rect.y1))
    if cut.x1 < rect.x1:
        left.append(Rect(cut.x1, rect.y0, rect.x1, rect.y1))
    x0, x1 = max(rect.x0, cut.x0), min(rect.x1, cut.x1)
    if rect.y0 < cut.y0:
        left.append(Rect(x0, rect.y0, x1, cut.y0))
    if cut.y1 < rect.y1:
        left.append(Rect(x0, cut.y1, x1, rect.y1))
    return left


def _joined(a: Rect, b: Rect) -> bool:
    """Whether `a` and `b` share area, an edge or a corner, as KLayout's
    merge joins polygons."""
    return min(a.x1, b.x1) >= max(a.x0, b.x0) and min(a.y1, b.y1) >= max(a.y0, b.y0)


def _meeting(rects: Sequence[Rect]) -> Iterator[tuple[int, int]]:
    """The pairs of `rects`, by index, whose x ranges overlap or touch, a
    corner's touch among them: a sweep in x, which compares a rectangle
    only with those whose range still reaches its left end, rather than
    with every other."""
    order = sorted(range(len(rects)), key=lambda k: rects[k].x0)
    reaching: list[int] = []
    for k in order:
        left = rects[k].x0
        reaching = [j for j in reaching if rects[j].x1 >= left]
        yield from ((k, j) for j in reaching)
        reaching.append(k)


def _across(first: Sequence[Rect], second: Sequence[Rect]) -> Iterator[tuple[int, int]]:
    """The pairs of a rectangle of `first` and one of `second`, by their
    indices in each, whose x ranges overlap or touch (`_meeting`)."""
    both = [*first, *second]
    for a, b in _meeting(both):
        i, j = (a, b) if a < b else (b, a)
        if i < len(first) <= j:
            yield i, j - len(first)


def _groups(rects: Sequence[Rect]) -> list[list[int]]:
    """The indices of `rects` grouped into the regions that KLayout's
    merge makes of them, those joined (`_joined`), transitively: each
    group in the order of its first rectangle, the groups in the order of
    theirs."""
    parent = list(range(len(rects)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, j in _meeting(rects):
        if _joined(rects[i], rects[j]):
            parent[find(i)] = find(j)
    groups: dict[int, list[int]] = {}
    for i in range(len(rects)):
        groups.setdefault(find(i), []).append(i)
    return list(groups.values())


def _merged(rects: Sequence[Rect]) -> list[list[Rect]]:
    """`rects` grouped into regions (`_groups`)."""
    return [[rects[i] for i in group] for group in _groups(rects)]


# An edge of a region's boundary: the side that faces out of the region,
# "left", "right", "bottom" or "top"; where it stands across (its x of a
# left or right edge, its y else); and where it runs from and to along.
Edge = tuple[str, int, int, int]


def boundary(rects: Sequence[Rect]) -> list[Edge]:
    """The edges of the union of `rects`, a region, each with the side that
    faces out of it, collinear stretches joined."""
    xs = sorted({r.x0 for r in rects} | {r.x1 for r in rects})
    ys = sorted({r.y0 for r in rects} | {r.y1 for r in rects})

    def inside(i: int, j: int) -> bool:
        if not (0 <= i < len(xs) - 1 and 0 <= j < len(ys) - 1):
            return False
        x, y = (xs[i] + xs[i + 1]) / 2, (ys[j] + ys[j + 1]) / 2
        return any(r.x0 < x < r.x1 and r.y0 < y < r.y1 for r in rects)

    cells = {
        (i, j) for i in range(len(xs) - 1) for j in range(len(ys) - 1) if inside(i, j)
    }
    pieces: dict[tuple[str, int], list[tuple[int, int]]] = {}
    for i, j in cells:
        for side, di, dj in (
            ("left", -1, 0),
            ("right", 1, 0),
            ("bottom", 0, -1),
            ("top", 0, 1),
        ):
            if (i + di, j + dj) in cells:
                continue
            if side in ("left", "right"):
                at = xs[i] if side == "left" else xs[i + 1]
                pieces.setdefault((side, at), []).append((ys[j], ys[j + 1]))
            else:
                at = ys[j] if side == "bottom" else ys[j + 1]
                pieces.setdefault((side, at), []).append((xs[i], xs[i + 1]))
    found: list[Edge] = []
    for (side, at), spans in sorted(pieces.items()):
        spans.sort()
        low, high = spans[0]
        for start, end in spans[1:]:
            if start <= high:
                high = max(high, end)
            else:
                found.append((side, at, low, high))
                low, high = start, end
        found.append((side, at, low, high))
    return found


# Each side, the one that faces it, and whether its region lies above the
# other's across: a marker's right edge faces a diffusion's left edge
# further right.
_FACING = {
    "right": ("left", 1),
    "left": ("right", -1),
    "top": ("bottom", 1),
    "bottom": ("top", -1),
}


def separation(marker: Sequence[Edge], active: Sequence[Edge]) -> float | None:
    """The least distance between an edge of `marker` and one of `active`
    that face each other, each on the other's outer side, by the Euclidean
    distance between them, as KLayout's `separation` with the `euclidian`
    metric measures two layers' regions, whose default ignores edges at
    90 degrees: 0 where they abut, which it finds too, collinear edges
    counting only where their spans touch or overlap (it pairs no
    collinear edges further apart along), and None where no edges face
    each other, as of a region wholly inside the other."""
    least: float | None = None
    for side, at, low, high in marker:
        facing, sign = _FACING[side]
        for other, across, start, end in active:
            if other != facing or (across - at) * sign < 0:
                continue
            along = max(0, start - high, low - end)
            if across == at and along > 0:
                continue
            distance = math.hypot(across - at, along)
            if least is None or distance < least:
                least = distance
    return least


def large_markers(
    shapes: Sequence[Shape], figures: pdk_pb2.InterveningRows
) -> list[Marker]:
    """Each connected region of a marker layer of `figures` larger than its
    side both ways, in the order of the figures' markers."""
    found: list[Marker] = []
    for marker in figures.markers:
        rects = [s.rect for s in shapes if s.layer == marker.layer]
        for group in _merged(rects):
            box = Rect.bounding(group)
            if (
                box.width > figures.marker_side_nm
                and box.height > figures.marker_side_nm
            ):
                found.append(Marker(tuple(group), box, marker.layer, marker.rule))
    return found


@dataclass(frozen=True)
class Channel:
    """A transistor's channel: the connected region of diffusion under
    poly (`rects`), its box, and the diffusion that holds it
    (`active`)."""

    rects: tuple[Rect, ...]
    box: Rect
    active: tuple[Rect, ...]


def channels(shapes: Sequence[Shape]) -> list[Channel]:
    """Each channel of `shapes` that no resistor's marker or body touches,
    with the connected diffusion that holds it."""
    diffusion = [s.rect for s in shapes if s.layer in _DIFFUSION]
    poly = [s.rect for s in shapes if s.layer == _POLY]
    resistor = [s.rect for s in shapes if s.layer in _RESISTOR]
    # Each gate's piece, with the index of the diffusion that it is of.
    pieces = [
        (piece, d)
        for d, p in _across(diffusion, poly)
        if (piece := _intersection(diffusion[d], poly[p])) is not None
    ]
    gates = [piece for piece, _ in pieces]
    active = _groups(diffusion)
    region = {d: k for k, group in enumerate(active) for d in group}
    touched = {g for g, r in _across(gates, resistor) if gates[g].touches(resistor[r])}
    found: list[Channel] = []
    for group in _groups(gates):
        if touched.intersection(group):
            continue
        holding = active[region[pieces[group[0]][1]]]
        found.append(
            Channel(
                tuple(gates[g] for g in group),
                Rect.bounding(gates[g] for g in group),
                tuple(diffusion[d] for d in holding),
            )
        )
    return found


def ties(shapes: Sequence[Shape]) -> list[Rect]:
    """The cell's contacted substrate ties, as rectangles: its diffusion
    under the p implant, of a connected region that a contact touches,
    outside every n-well."""
    diffusion = [s.rect for s in shapes if s.layer in _DIFFUSION]
    implant = [s.rect for s in shapes if s.layer == _P_IMPLANT]
    contacts = [s.rect for s in shapes if s.layer == _CONTACT]
    wells = [s.rect for s in shapes if s.layer == _NWELL]
    p_diffusion = [
        piece
        for d, i in _across(diffusion, implant)
        if (piece := _intersection(diffusion[d], implant[i])) is not None
    ]
    contacted = {
        k
        for k, c in _across(p_diffusion, contacts)
        if p_diffusion[k].overlaps(contacts[c])
    }
    found: list[Rect] = []
    for group in _groups(p_diffusion):
        if not contacted.intersection(group):
            continue
        left = [p_diffusion[k] for k in group]
        for well in wells:
            left = [piece for rect in left for piece in _minus(rect, well)]
        found += left
    return found


def crosses(marker: Rect, channel: Rect, rows: Sequence[Rect], gap: int) -> bool:
    """Whether `rows` cross the space between `marker`'s box and
    `channel`'s, as the package's deck reads it (`row_crosses_channel`):
    across the larger of their gaps in x and in y, the corridor between
    them as wide as the channel's side and `gap` past each end; within it,
    rows that cover the side from its near end, which the first reaches,
    to its far end, with gaps of at most `gap` between them."""
    x_gap = max(channel.x0 - marker.x1, marker.x0 - channel.x1, 0)
    y_gap = max(channel.y0 - marker.y1, marker.y0 - channel.y1, 0)
    horizontal = x_gap >= y_gap
    if horizontal:
        near, far = (
            (marker.x1, channel.x0)
            if channel.x0 >= marker.x1
            else (channel.x1, marker.x0)
        )
        corridor = (near + 1, channel.y0 - gap, far - 1, channel.y1 + gap)
    else:
        near, far = (
            (marker.y1, channel.y0)
            if channel.y0 >= marker.y1
            else (channel.y1, marker.y0)
        )
        corridor = (channel.x0 - gap, near + 1, channel.x1 + gap, far - 1)
    # RBA::Box sorts its corners, so that a channel inside the marker's box,
    # beside a concave marker, has its corridor between the two all the
    # same; a corridor of no width holds nothing.
    x0, x1 = sorted((corridor[0], corridor[2]))
    y0, y1 = sorted((corridor[1], corridor[3]))
    if x0 == x1 or y0 == y1:
        return False
    box = Rect(x0, y0, x1, y1)
    parts = [p for r in rows if (p := _intersection(r, box)) is not None]
    intervals = sorted(
        (b.y0, b.y1) if horizontal else (b.x0, b.x1)
        for b in (Rect.bounding(group) for group in _merged(parts))
    )
    covered, finish = (
        (channel.y0, channel.y1) if horizontal else (channel.x0, channel.x1)
    )
    started = False
    for low, high in intervals:
        if not started:
            # A row must reach the near end; spacing alone can't make one
            # wholly past the channel count.
            if not (low <= covered < high):
                continue
            started = True
        else:
            if high <= covered:
                continue
            if low - covered > gap:
                return False
        covered = max(covered, high)
        if covered >= finish:
            return True
    return False


def _um(nm: float) -> str:
    return f"{nm / 1000:g}"


def unprotected(
    cell: str,
    shapes: Sequence[Shape],
    rules: pdk_pb2.LayoutRules,
    named: Callable[[Rect], str] = lambda _: "",
) -> list[str]:
    """What breaks `rules`' intervening rows in `shapes`, the flat shapes
    of the cell `cell`: each channel whose diffusion is nearer a large
    marker than the fill's reach, edge to facing edge (`separation`),
    without a row crossing the space between them (`crosses`), naming the
    marker, the channel, as `named` names where it is (a row's name, ""
    where it is no row's), and the tap row that answers it, of the net of
    the cell's substrate ties, where it has one, and of a channel beside
    the marker, as the deck's corridor runs across x, a guard ring, whose
    column answers it. None where the descriptor asks for no row."""
    figures = rules.intervening_rows
    if not figures.markers:
        return []
    markers = large_markers(shapes, figures)
    if not markers:
        return []
    rows = ties(shapes)
    netted = [s for s in shapes if s.layer in _DIFFUSION and s.net]
    nets = sorted(
        {
            netted[k].net
            for k, r in _across([s.rect for s in netted], rows)
            if netted[k].rect.overlaps(rows[r])
        }
    )
    tap = f'tap("{nets[0]}")' if len(nets) == 1 else "a tap of the substrate's net"
    problems: list[str] = []
    edges = [boundary(marker.rects) for marker in markers]
    for found in channels(shapes):
        active = boundary(found.active)
        for marker, around in zip(markers, edges, strict=True):
            near = separation(around, active)
            if near is None or near >= figures.reach_nm:
                continue
            if crosses(marker.box, found.box, rows, figures.gap_nm):
                continue
            where = named(found.box)
            box, at = marker.box, found.box
            beside = max(at.x0 - box.x1, box.x0 - at.x1, 0) >= max(
                at.y0 - box.y1, box.y0 - at.y1, 0
            )
            column = (
                ", or a guard ring around the channel's rows, `ring(...)`, "
                "whose column stands between them"
                if beside
                else ""
            )
            problems.append(
                f"{cell}: the channel at {found.box}"
                + (f", in row {where!r}," if where else ",")
                + f" is {_um(near)} um from the {marker.layer} at {marker.box}, "
                f"{_um(marker.box.width)} x {_um(marker.box.height)} um, with no "
                "contacted substrate tie across the space between them, along "
                f"the channel's side and {_um(figures.gap_nm)} um past each end, "
                f"with gaps of {_um(figures.gap_nm)} um at most ({marker.rule}): "
                f"state {tap} between them{column}, or keep the channel's "
                f"diffusion {_um(figures.reach_nm)} um from the marker"
            )
    return problems
