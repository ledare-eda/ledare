"""The redundant cuts' check of a finished cell: each connection by one cut
where its two conductors have room for two, in the sign-off report's
findings (ic/ledare/docs/proposals/done/signoff.md, "Guidelines with a
figure").

SKY130's x.18, flagged RR, "Recommended rule at any IP level", reads: "Use
redundant mcon, via, via2, via3 and via4"; "Locations where additional
vias/contacts can be added to existing single vias/contacts will be
identified by this rule"; "Single via under areaid.core and areaid.standarc
are excluded from the single via check", markers that Ledare draws neither
of. GF180MCU's contact and via pages advise the same without a rule, 7.12's
note 2, "For better yield and reliability try to avoid single contacts on
any layer", and 7.14's note 3, of vias. Neither states a figure. A
redundant cut is a second beside the first, a double via, so the check
reads the cell flat, its children's shapes with its own, for each cut that
the PDK's answer names (`RedundantCutRules.cuts`):

- a connection is a piece of the cut's conductor below and one of its
  conductor above, each the shapes of the layer and of one net that touch,
  with the cuts of the layer between the two; one by a single cut is held;
- two cuts fit where each lies within one of the shapes that the single
  cut lands on, of each conductor, by the descriptor's enclosures of the
  cut, its sides on two opposite sides and its ends on the other two,
  either way round, and keeps the layer's space from the other and from
  every other cut of the layer along x or along y (`fits`): room for the
  single cut and a second, by the descriptor's cut sizes, spaces and
  enclosures. That the single cut may move to make room, as a tap's strip
  one cut long centres its cut, is Ledare's reading of "can be added to";
  a place that straddles two shapes of a conductor, or nearer another cut
  on a diagonal, as DRC's corner space allows, the check doesn't measure;
  nor a crossing of the two pieces elsewhere, where a cut would be another
  path, not a second beside the single one;
- an item is the cut's net and its layer, "vdd: mcon", the net as the cell
  names it, a placed block's port by its parent's net (`cell.Nets`), as the
  contact coverage names its items, at the item's first such connection
  from the bottom left, with how many it has; a finding has no value, as
  every one breaks the rule.

The descriptor's answer says what it holds: the cuts (`limits`); a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Cell, Nets, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.signoff import report_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2

HAZARD = "redundant_cuts"

# The side of the squares of the index that finds shapes near a place, in
# nm: about a cut's pitch and a wire's width, so that a query reads few.
_BUCKET_NM = 2000


class _Index:
    """The rectangles of a layer by the squares of a grid that they touch,
    to find those near a place."""

    def __init__(self, rects: Sequence[Rect]) -> None:
        self.rects = rects
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)
        for i, r in enumerate(rects):
            for key in self._keys(r):
                self._buckets[key].append(i)

    @staticmethod
    def _keys(r: Rect) -> Iterator[tuple[int, int]]:
        for ix in range(r.x0 // _BUCKET_NM, r.x1 // _BUCKET_NM + 1):
            for iy in range(r.y0 // _BUCKET_NM, r.y1 // _BUCKET_NM + 1):
                yield ix, iy

    def near(self, r: Rect) -> list[int]:
        """The rectangles that touch or overlap `r`, or come near it, by
        index, each once."""
        found = {i for key in self._keys(r) for i in self._buckets.get(key, [])}
        return sorted(found)


def pieces(rects: Sequence[Rect], nets: Sequence[str]) -> list[int]:
    """Which piece of `rects`, one layer's, each is in: the rectangles of
    one net, `nets`' each, that touch or overlap, joined; a piece by the
    index of its first. A shape without a net, a channel's, joins none, as
    a source and a drain on either side of a gate are no conductor."""
    parent = list(range(len(rects)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    index = _Index(rects)
    for i, r in enumerate(rects):
        if not nets[i]:
            continue
        for j in index.near(r):
            if j < i and nets[j] == nets[i] and r.touches(rects[j]):
                a, b = root(i), root(j)
                if a != b:
                    parent[max(a, b)] = min(a, b)
    return [root(i) for i in range(len(rects))]


@dataclass(frozen=True)
class Enclosures:
    """How far a cut's conductor below and its conductor above must enclose
    it: each on two opposite sides, and by its ends on the other two."""

    below: tuple[int, int]
    above: tuple[int, int]


# A closed range of places, (x0, y0, x1, y1), in nm, which may be a line or
# a point, as a rectangle can't.
_Range = tuple[int, int, int, int]


def _corners(r: Rect, enclosure: tuple[int, int], size: int) -> Iterator[_Range]:
    """Where the bottom left corner of a cut `size` wide may be within `r`,
    by `enclosure`, its sides and its ends, either way round."""
    sides, ends = enclosure
    for ex, ey in sorted({(sides, ends), (ends, sides)}):
        x0, y0 = r.x0 + ex, r.y0 + ey
        x1, y1 = r.x1 - ex - size, r.y1 - ey - size
        if x0 <= x1 and y0 <= y1:
            yield x0, y0, x1, y1


def fits(
    lows: Sequence[Rect],
    highs: Sequence[Rect],
    others: Sequence[Rect],
    size: int,
    space: int,
    enclosures: Enclosures,
) -> bool:
    """Whether two cuts `size` wide fit, `space` apart, each within one of
    `lows`, the shapes of the conductor below that a single cut lands on,
    and one of `highs`, of the conductor above, by their `enclosures`, and
    each `space` from every one of `others`, the layer's other cuts near
    them, along x or along y: so that the single cut and a second could be
    drawn there."""
    free: list[tuple[int, int]] = []
    for low in lows:
        for high in highs:
            if not low.overlaps(high):
                continue
            for a in _corners(low, enclosures.below, size):
                for b in _corners(high, enclosures.above, size):
                    both = (
                        max(a[0], b[0]),
                        max(a[1], b[1]),
                        min(a[2], b[2]),
                        min(a[3], b[3]),
                    )
                    if both[0] <= both[2] and both[1] <= both[3]:
                        free += _free(both, others, size, space)
    if not free:
        return False
    pitch = size + space
    xs = [x for x, _ in free]
    ys = [y for _, y in free]
    return max(xs) - min(xs) >= pitch or max(ys) - min(ys) >= pitch


def _free(
    corners: _Range, cuts: Sequence[Rect], size: int, space: int
) -> list[tuple[int, int]]:
    """The corners in `corners` that put a cut `size` wide `space` from each
    of `cuts` along x or along y, at the extremes of where they may be:
    each cut rules out an open range of corners, so the free corners
    furthest apart, along x or along y, lie at an end of `corners` or of a
    range that a cut rules out, both ways."""
    x0, y0, x1, y1 = corners
    near = [
        c
        for c in cuts
        if c.x1 + space > x0
        and c.x0 - space - size < x1
        and c.y1 + space > y0
        and c.y0 - space - size < y1
    ]
    xs = {x0, x1} | {c.x1 + space for c in near} | {c.x0 - space - size for c in near}
    ys = {y0, y1} | {c.y1 + space for c in near} | {c.y0 - space - size for c in near}
    return [
        (x, y)
        for x in sorted(x for x in xs if x0 <= x <= x1)
        for y in sorted(y for y in ys if y0 <= y <= y1)
        if not any(
            c.x0 - space - size < x < c.x1 + space
            and c.y0 - space - size < y < c.y1 + space
            for c in near
        )
    ]


@dataclass(frozen=True)
class Single:
    """A connection by one cut where a second fits: the cut, its layer, and
    the net, as the cell names it."""

    cut: Rect
    layer: str
    net: str


def singles(
    shapes: Sequence[tuple[str, Shape]],
    nets: Nets,
    tech: Tech,
    held: Sequence[str],
) -> list[Single]:
    """Each connection by one cut of a layer in `held` where a second fits,
    of `shapes`, a cell's flat, each with the path of the cell that holds
    it, on the PDK of `tech`."""
    by_layer: dict[str, list[tuple[str, Shape]]] = defaultdict(list)
    for path, shape in shapes:
        by_layer[shape.layer].append((path, shape))
    found: list[Single] = []
    for name in held:
        cut = tech.cut(name)
        drawn = by_layer.get(name, [])
        if not drawn:
            continue
        rects = [s.rect for _, s in drawn]
        # A cut lands on one of its layers below, a contact on diffusion,
        # tap or poly, each a conductor of its own.
        lows = {
            layer: _Conductor(_shapes(by_layer, layer, nets)) for layer in cut.below
        }
        highs = _Conductor(_shapes(by_layer, cut.above, nets))
        above = _enclosure(tech, cut.above, name)
        connections: dict[tuple[str, int, int], list[int]] = defaultdict(list)
        for i, r in enumerate(rects):
            high = highs.piece_of(r)
            for layer, conductor in lows.items():
                low = conductor.piece_of(r)
                if low is not None and high is not None:
                    connections[layer, low, high].append(i)
                    break
        index = _Index(rects)
        for (layer, low, high), members in connections.items():
            if len(members) != 1:
                continue
            (i,) = members
            # Beside it: within the shapes that it lands on.
            landing_low = lows[layer].under(rects[i])
            landing_high = highs.under(rects[i])
            area = Rect.bounding([*landing_low, *landing_high])
            others = [
                rects[j]
                for j in index.near(area.grown(cut.space_nm + cut.size_nm))
                if j != i
            ]
            enclosures = Enclosures(below=_enclosure(tech, layer, name), above=above)
            if fits(
                landing_low,
                landing_high,
                others,
                cut.size_nm,
                cut.space_nm,
                enclosures,
            ):
                path, shape = drawn[i]
                found.append(Single(shape.rect, name, nets.net(path, shape.net)))
    return found


def _shapes(
    by_layer: dict[str, list[tuple[str, Shape]]], layer: str, nets: Nets
) -> list[tuple[Rect, str]]:
    """`layer`'s shapes, each with its net as the cell names it, or none."""
    return [
        (s.rect, nets.net(path, s.net) if s.net else "")
        for path, s in by_layer.get(layer, [])
    ]


class _Conductor:
    """A conductor's shapes, flat, with their nets as the cell names them,
    and the pieces that they make."""

    def __init__(self, shapes: Sequence[tuple[Rect, str]]) -> None:
        self.rects = [r for r, _ in shapes]
        self._of = pieces(self.rects, [net for _, net in shapes])
        self._index = _Index(self.rects)

    def piece_of(self, cut: Rect) -> int | None:
        """The piece that holds `cut`: of a shape that overlaps it."""
        for i in self._index.near(cut):
            if self.rects[i].overlaps(cut):
                return self._of[i]
        return None

    def under(self, cut: Rect) -> list[Rect]:
        """The shapes that `cut` lands on: those that overlap it."""
        return [
            self.rects[i] for i in self._index.near(cut) if self.rects[i].overlaps(cut)
        ]


def _enclosure(tech: Tech, layer: str, cut: str) -> tuple[int, int]:
    """How far `layer`, a cut's conductor below or above, must enclose it,
    its sides and its ends; `DescriptorTest` requires the rule of each cut
    that a PDK's answer holds."""
    enclosure = tech.enclosure(layer, cut)
    return enclosure.sides, enclosure.ends


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: pdk_pb2.RedundantCuts,
) -> list[report_pb2.SignoffFinding]:
    """The redundant cuts' findings of finished `cell`, whose modules
    `package` has, on the PDK of `tech`: an item for each net and cut layer
    with a connection by one cut where two fit, at its first from the bottom
    left, by item; none where the PDK doesn't answer the hazard by the cuts
    that it holds."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = singles(list(cell.flat()), Nets(cell, package), tech, hazard.limits.cuts)
    by_item: dict[str, list[Single]] = defaultdict(list)
    for single in found:
        by_item[f"{single.net}: {single.layer}"].append(single)
    result = []
    for item in sorted(by_item):
        these = sorted(by_item[item], key=lambda s: (s.cut.y0, s.cut.x0))
        first = these[0]
        cut = tech.cut(first.layer)
        between = f"between {' or '.join(cut.below)} and {cut.above}"
        context = (
            f"a connection by one {first.layer}, {between}, with room for two"
            if len(these) == 1
            else f"{len(these)} connections by one {first.layer}, {between}, each "
            "with room for two"
        )
        result.append(
            report_pb2.SignoffFinding(
                hazard=HAZARD,
                item=item,
                x_um=first.cut.cx / 1000,
                y_um=first.cut.cy / 1000,
                source=hazard.source,
                guideline=hazard.guideline,
                context=context,
            )
        )
    return result
