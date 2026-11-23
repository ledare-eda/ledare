"""G13's finishing of a cell's metal: wider lines and end pads at cuts.

`widen_lines` adds metal beside the cell's least-width metal lines, by
the PDK's relaxed figure, where the finished cell has room, and records
why it leaves each line that it doesn't widen by the whole figure
(`WidthOutcome`). `room_findings` is G13's check of the finished cell,
apart from that pass: each line still at the least width that has room
for the whole figure, with the statement or the pass's outcome that
explains it. `end_pads` pads the cell's cuts at the ends of narrow
lines, as the PDK's end-pad guideline asks, where room allows, and fills
the notch that a pad would leave beside more of its net with that net's
metal (`_notch_fill`), where the fill has room too.

Nothing here moves a route, a pin or a child cell. The caller supplies
the shapes of the finished children as obstacles, and runs these before
the cell's final checks and freeze. Each decision is the same whatever
order the shapes were drawn in, and mirrors with the cell: a mirrored
pair of lines, or of cuts, takes the same addition, or neither does, and
so does a matched group, of lines, or of filled pads.
"""

from __future__ import annotations

import itertools
import math
from collections import Counter, defaultdict
from collections.abc import (
    Callable,
    Collection,
    Hashable,
    Iterable,
    Iterator,
    Mapping,
    Sequence,
)
from dataclasses import dataclass, field

from ledare.layout import _core, abutment, connectivity
from ledare.layout.cell import Cell, G13Line, Pin, Shape
from ledare.layout.geometry import Rect, covered
from ledare.layout.rows.declarations import Edge
from ledare.layout.spacing import DeckPlate, deck_plates
from ledare.layout.tech import Tech
from ledare.layout.techniques import (
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoNotchFill,
)

# What explains a G13 finding (`G13Line.statement`): a block's statement,
# or the width pass's outcome for the line.
STATED = "least_widths"
OUTCOME = "outcome"

# Why the width pass leaves a line below the whole figure. The sign-off
# shows these beside the G13 check's findings that they explain.
UNIT_STATED = "least_widths keeps a line of its mirror pair or matched group"
NO_IMAGE = "its net's mirror image has no drawn line to widen alike"
NO_PARTNER = "its matched net has no drawn partner line to widen alike"
IMAGE_BLOCKED = "its mirror image has no room for the same addition"
GROUP_BLOCKED = "its matched group has no room for the same addition"
GROUP_SPLIT = "no room to split, as its matched group widens alike"
AMBIGUOUS = (
    "it stands on the cell's mirror axis with room on one side or the "
    "other but not both, which has no mirror-symmetric choice"
)
CONTESTED = "a facing line wants the same room, and neither takes it"
STEP = "only a smaller grid step had room beside a line at the least space"
PARTIAL = "only a stretch between wider metal had room"

# Why an end pad isn't drawn, beside the measured blockers.
COVERED = "already covered"
STATED_PADS = "no_end_pads"
STATED_ENCLOSURES = "least_enclosures"
STATED_SPACES = "least_spaces"
ON_PIN = "its net's pin, the metal that a parent lands on"
STATED_CAPS = "least_end_caps"
# Why a gate's end cap stays at the least, beside the measured blockers.
IMAGE_CAP_BLOCKED = "its mirror image's end cap has no room"
NO_IMAGE_CAP = "its net's mirror image has no gate end capped alike"
CONTESTED_CAP = "a neighbouring end cap wants the same room, and neither takes it"
MATCHED_CAP = "its matched group's end caps aren't lengthened alike"
CAP_NOTCH = "a notch in its net's poly"
OTHER_IMPLANT = "the other implant, which may not touch a gate's poly near it"
IMAGE_PAD_BLOCKED = "its mirror image's pad has no room"
CONTESTED_PAD = "a neighbouring cut's pad wants the same room, and neither takes it"
NO_IMAGE_PAD = "its net's mirror image has no cut padded alike"
# Why a pad or an end cap goes without, with every other that mirroring
# joins it to, where they aren't closed under their mirrors, so that
# pairing them would choose among them (`_mirror_groups`).
AMBIGUOUS_IMAGE = "its mirror images aren't closed under the cell's mirrors"
# A subcell's cut whose mirror image, the cell's own, a statement of the
# cell's keeps unpadded: the mirror keeps it so, not the statement, which
# covers no cut of the subcell's (`covers`, `Shape.scope`).
IMAGE_STATED = "its mirror image keeps no pad by a statement"
# A subcell's cut whose pad a fill joins to the cell's own, whose fill a
# statement of the cell's keeps out: the partner keeps it so.
PARTNER_FILL_STATED = "the pad that its fill joins keeps no fill by a statement"
POLY_TO_COMP = "poly-to-diffusion spacing"
# Why G13 adds no metal where it would stand within a MIM capacitor's space
# of the capacitor's bottom plate as its decks grow it, the plate's own
# net's metal too (`_near_plate`).
PLATE_SPACE = "the MIM plate's space"
# Why a pad that would leave a notch beside more of its net, or beside a
# neighbouring pad of its net (`WITH_PAD`), goes without: the notch, and
# why the same-net fill doesn't close it (`_notch_fill`); or the pads' fill
# that a statement declines, or that their mirror images or matched group
# don't take alike.
NOTCH = "same-net notch spacing"
WITH_PAD = " with a neighbouring pad"
CORNER_NOTCH = ", at a corner, which no fill of the gap closes"
NARROW_NOTCH = ", over a run narrower than a line, too short to fill"
FILL_NOTCH = ", whose fill would leave notches of its own"
FILL_NECK = ", whose fill would make a narrow corner"
FILL_ROOM = ", whose fill has no room beside other nets"
FILL_COMP = ", whose fill would stand too near diffusion"
FILL_PLATE = ", beside a capacitor's bottom plate, which a fill would join"
FILL_PLATE_SPACE = ", whose fill would stand within the MIM plate's space"
FILL_GATE = ", whose fill would stand over a transistor's gate"
FILL_APART = (
    ", beside more of its net that its layer doesn't join it to, which a fill "
    "would join there"
)
# Why a pad goes without that the finished cell would hold in a notch, a
# gap or a corner meeting of its net's metal, or whose mirror image or
# matched group's pad would: a pad that a later reading withdrew covered
# the room between them when it was judged (`_withdrawn_notches`).
UNCOVERED_NOTCH = (
    f"{NOTCH}, where a pad that a later reading withdrew covered the gap when "
    "this one or a pad tied to it was judged"
)
STATED_FILL = "no_notch_fill"
IMAGE_FILL = "its mirror image's pad isn't filled alike"
MATCHED_FILL = "its matched group's pads aren't filled alike"
MATCHED_PAD = "its matched group's pads aren't drawn alike"


@dataclass(frozen=True)
class Widening:
    """One line's added metal and the increase across its narrow axis."""

    line: Shape
    added: tuple[Rect, ...]
    nm: int
    partial: bool = False


@dataclass(frozen=True)
class WidthOutcome:
    """Why the width pass left a line below the whole figure."""

    line: Shape
    reason: str


@dataclass(frozen=True)
class EndPad:
    """One end pad drawn around a cut, with the same-net fill drawn with
    it, which the pads that it joins share, or why it isn't."""

    cut: Shape
    line: Shape
    pad: Shape | None
    why: str = ""
    fills: tuple[Shape, ...] = ()


@dataclass(frozen=True)
class KeepOff:
    """A gate that G13's added metal keeps off, but for the metal of the
    nets in `nets`: a `same_metal` statement's member keeps all of it
    off, and a member of a group that asks for no unrelated conductors
    keeps off the metal of nets other than its terminals'."""

    rect: Rect
    nets: frozenset[str] = frozenset()


@dataclass(frozen=True)
class Room:
    """What G13's added metal keeps clear of, besides the shapes near it:
    the cell's `box`, its `pins` of other nets, the sides where it abuts
    its neighbours (`abutting`) with the shapes that may meet them there
    (`allowed`), the distances that the block's spacing statements keep
    between pairs of nets on a layer (`separations`, measured along x or
    along y, as their check measures them), the gates that it keeps off
    (`keep_off`), the larger spaces that capacitors' bottom plates
    keep (`capacitor_bases`, `capacitor_spacing`), and the block's
    `least_spaces` statements, which let the pairs of nets that they cover
    stand at the least space where the layout's drawn space keeps others'
    metal at the relaxed space (`drawn_space`); and the MIM capacitors'
    bottom plates as their decks grow them (`deck_plates`,
    `spacing.deck_plates`), whose space every addition of their layer
    keeps, of whatever net (`_near_plate`), with the metal drawn on and
    near them (`plate_metal`)."""

    tech: Tech
    box: Rect
    pins: Sequence[Pin] = ()
    abutting: Collection[Edge] = ()
    allowed: Mapping[Edge, Sequence[Shape]] = field(default_factory=dict)
    separations: Mapping[tuple[str, str, str], int] = field(default_factory=dict)
    keep_off: Sequence[KeepOff] = ()
    capacitor_bases: Mapping[tuple[str, Rect], int] = field(default_factory=dict)
    least_spaces: Sequence[LeastSpaces] = ()
    deck_plates: Sequence[DeckPlate] = ()
    # The metal drawn on and near the plates so grown, within their space
    # of a reach (`grown_plates`), which every reading of the plates holds,
    # a round's conflict check's too, which reads its proposals alone.
    plate_metal: Sequence[Shape] = ()


def drawn_space(room: Room, layer: str, a: str, b: str) -> int:
    """The space at which the layout draws nets `a`'s and `b`'s metal apart
    on `layer`: Ledare's relaxed space (`Tech.relaxed_space`) between two
    nets, but the least where a `least_spaces` statement covers the pair,
    on a PDK without the figure, or for one net."""
    tech = room.tech
    relaxed = tech.relaxed_space(layer)
    if (
        relaxed is None
        or a == b
        or not a
        or not b
        or any(s.covers(a, b, layer) for s in room.least_spaces)
    ):
        return tech.space(layer)
    return relaxed


def capacitor_spacing(
    tech: Tech, shapes: Sequence[Shape]
) -> dict[tuple[str, Rect], int]:
    """The bottom plates that require more than ordinary metal space."""
    result: dict[tuple[str, Rect], int] = {}
    for capacitor in tech.rules.capacitors:
        plates = [s.rect for s in shapes if s.layer == capacitor.plate]
        for shape in shapes:
            if shape.layer == capacitor.bottom and any(
                shape.rect.overlaps(plate) for plate in plates
            ):
                key = (shape.layer, shape.rect)
                result[key] = max(result.get(key, 0), capacitor.space_nm)
    return result


_BIN = 2000


class _Near:
    """Shapes by layer and by the squares of a grid that they overlap, so
    that a query reads only the shapes near a rectangle, in the order in
    which they were added."""

    def __init__(self, shapes: Iterable[Shape] = ()) -> None:
        self.shapes: list[Shape] = []
        self._bins: dict[tuple[str, int, int], list[int]] = defaultdict(list)
        for shape in shapes:
            self.add(shape)

    def add(self, shape: Shape) -> None:
        index = len(self.shapes)
        self.shapes.append(shape)
        r = shape.rect
        for i in range(r.x0 // _BIN, r.x1 // _BIN + 1):
            for j in range(r.y0 // _BIN, r.y1 // _BIN + 1):
                self._bins[(shape.layer, i, j)].append(index)

    def indices(self, layers: Iterable[str], rect: Rect, reach: int) -> list[int]:
        """The indices of the shapes on `layers` that may stand within
        `reach` of `rect`, in the order of adding."""
        found: set[int] = set()
        for layer in layers:
            for i in range((rect.x0 - reach) // _BIN, (rect.x1 + reach) // _BIN + 1):
                for j in range(
                    (rect.y0 - reach) // _BIN, (rect.y1 + reach) // _BIN + 1
                ):
                    found.update(self._bins.get((layer, i, j), ()))
        return sorted(found)

    def near(self, layers: Iterable[str], rect: Rect, reach: int) -> list[Shape]:
        """The shapes on `layers` that may stand within `reach` of `rect`."""
        return [self.shapes[i] for i in self.indices(layers, rect, reach)]


class _Joined:
    """Which conductors' shapes their layer joins, touching, transitively,
    as one piece of a net's metal there: each shape's piece, which shapes
    added later join. Computed in Rust (joined.rs), through
    ledare.layout._core."""

    def __init__(self, tech: Tech, shapes: Iterable[Shape] = ()) -> None:
        self._joined = _core.Joined(tech._core)
        for shape in shapes:
            self.add(shape)

    def add(self, shape: Shape) -> None:
        self._joined.add(shape)

    def piece(self, shape: Shape) -> Shape:
        """A shape that stands for `shape`'s piece, the same for each of
        its shapes, the one that joined them last; `shape` itself if it
        isn't one of them."""
        return self._joined.piece(shape)


def _offsets(a: Rect, b: Rect) -> tuple[int, int]:
    return max(0, b.x0 - a.x1, a.x0 - b.x1), max(0, b.y0 - a.y1, a.y0 - b.y1)


def _closer(a: Rect, b: Rect, distance: int) -> bool:
    """Whether `a` and `b` stand nearer than `distance`, measured from
    edge to edge and from corner to corner (Euclidean), as DRC measures a
    space."""
    dx, dy = _offsets(a, b)
    return dx * dx + dy * dy < distance * distance


def _apart(a: Rect, b: Rect) -> int:
    """How far apart `a` and `b` stand along x or along y, whichever is
    more, as a spacing statement's check measures it."""
    return max(_offsets(a, b))


def _apart_at_all(a: Rect, b: Rect) -> bool:
    """Whether `a` and `b` stand apart, neither overlapping nor touching."""
    return _offsets(a, b) != (0, 0)


def _axis(rect: Rect, width: int) -> str | None:
    if rect.width == width and rect.height > width:
        return "x"
    if rect.height == width and rect.width > width:
        return "y"
    return None


def least_width_lines(tech: Tech, shapes: Iterable[Shape]) -> list[Shape]:
    """The metal lines among `shapes` at exactly their layer's least
    width, longer than wide, that G13 reads, in a canonical order: none
    of G13's own additions."""
    return sorted(
        (
            s
            for s in shapes
            if s.layer in tech.metals
            and not s.relaxed_strip
            and _axis(s.rect, tech.width(s.layer)) is not None
        ),
        key=_shape_key,
    )


def _strip(rect: Rect, side: str, nm: int) -> Rect:
    if side == "left":
        return Rect(rect.x0 - nm, rect.y0, rect.x0, rect.y1)
    if side == "right":
        return Rect(rect.x1, rect.y0, rect.x1 + nm, rect.y1)
    if side == "bottom":
        return Rect(rect.x0, rect.y0 - nm, rect.x1, rect.y0)
    return Rect(rect.x0, rect.y1, rect.x1, rect.y1 + nm)


def _outer(rect: Rect, strips: Sequence[Rect]) -> Rect:
    return Rect.bounding((rect, *strips))


def _narrow_corner(a: Rect, b: Rect) -> bool:
    """An added overlap whose diagonal is narrower than both metals."""
    width = min(a.x1, b.x1) - max(a.x0, b.x0)
    height = min(a.y1, b.y1) - max(a.y0, b.y0)
    if width <= 0 or height <= 0:
        return False
    if width >= min(a.width, b.width) or height >= min(a.height, b.height):
        return False
    least = min(a.width, a.height, b.width, b.height)
    return width * width + height * height < least * least


def _mirror(rect: Rect, axis: str, center: int) -> Rect:
    if axis == "x":
        return Rect(2 * center - rect.x1, rect.y0, 2 * center - rect.x0, rect.y1)
    return Rect(rect.x0, 2 * center - rect.y1, rect.x1, 2 * center - rect.y0)


def _shape_key(shape: Shape) -> tuple[str, int, int, int, int, str]:
    """Canonical geometry order, independent of the order of drawing."""
    r = shape.rect
    return shape.layer, r.x0, r.y0, r.x1, r.y1, shape.net


def _in_order(shapes: Iterable[Shape]) -> list[Shape]:
    """`shapes` in a canonical order (`_shape_key`), of two that tie a
    drawn one before a relaxed strip, as each pass of G13 reads what is
    drawn: so that the order of drawing changes neither what G13 adds nor
    what it records of why, which a cell's golden hash holds."""
    return sorted(shapes, key=lambda s: (*_shape_key(s), s.relaxed_strip, s.source))


def _reach(room: Room, layer: str, clearance: int) -> int:
    """How far from an addition on `layer` a shape can stop it."""
    return max(
        clearance,
        room.tech.space(layer),
        room.tech.relaxed_space(layer) or 0,
        room.tech.layer(layer).wide_space_nm,
        max(room.separations.values(), default=0),
        max(room.capacitor_bases.values(), default=0),
    )


def _cut_layers(tech: Tech, layer: str) -> tuple[str, ...]:
    return tuple(
        cut.name for cut in tech.rules.cuts if layer in cut.below or layer == cut.above
    )


def grown_plates(
    tech: Tech, shapes: Sequence[Shape]
) -> tuple[list[DeckPlate], tuple[Shape, ...]]:
    """The bottom plates of `shapes` as their decks grow them
    (`spacing.deck_plates`), and the shapes on a plate's layer within its
    space of one of its reaches, a `Room`'s `deck_plates` and
    `plate_metal`."""
    plates = deck_plates(tech, shapes)
    reaches = [
        (plate.layer, reach.grown(plate.space))
        for plate in plates
        for reach in dict.fromkeys(reach for _, reach in plate.parts)
    ]
    metal = tuple(
        shape
        for shape in shapes
        if any(shape.layer == layer and shape.rect.overlaps(r) for layer, r in reaches)
    )
    return plates, metal


def _within(rect: Rect, reach: Rect) -> Rect:
    """The part of `rect` within `reach`, which it overlaps."""
    return Rect(
        max(rect.x0, reach.x0),
        max(rect.y0, reach.y0),
        min(rect.x1, reach.x1),
        min(rect.y1, reach.y1),
    )


def _outside(rect: Rect, reach: Rect) -> list[Rect]:
    """The parts of `rect` outside `reach`, as rectangles: `rect` itself
    where it doesn't overlap the reach."""
    if not rect.overlaps(reach):
        return [rect]
    found: list[Rect] = []
    if rect.x0 < reach.x0:
        found.append(Rect(rect.x0, rect.y0, reach.x0, rect.y1))
    if reach.x1 < rect.x1:
        found.append(Rect(reach.x1, rect.y0, rect.x1, rect.y1))
    x0, x1 = max(rect.x0, reach.x0), min(rect.x1, reach.x1)
    if rect.y0 < reach.y0:
        found.append(Rect(x0, rect.y0, x1, reach.y0))
    if reach.y1 < rect.y1:
        found.append(Rect(x0, reach.y1, x1, rect.y1))
    return found


def _gap_filled(piece: Rect, region: Rect, metal: Sequence[Rect], grid: int) -> bool:
    """Whether the gap between `piece`, metal out of a bottom plate as its
    decks grow it, and `region`, a region of the plate, which stand apart,
    is all metal (`metal`), so that the two are of one piece of it and the
    deck's space between the plate and other metal, which it reads between
    edges that face each other across no metal, finds nothing there: a run
    from a long leg's foot, below the reach, meets the plate that the leg
    hangs from through the leg, and a strip on one side of the leg meets
    the strip on its other side through it. The gap spans the two's
    distance along each axis where they stand apart and their common span
    along it where they don't, a grid step either side of a line where
    they only meet on one."""

    def span(a0: int, a1: int, b0: int, b1: int) -> tuple[int, int]:
        if a1 <= b0:
            low, high = a1, b0
        elif b1 <= a0:
            low, high = b1, a0
        else:
            low, high = max(a0, b0), min(a1, b1)
        if low == high:
            return low - grid, high + grid
        return low, high

    x = span(piece.x0, piece.x1, region.x0, region.x1)
    y = span(piece.y0, piece.y1, region.y0, region.y1)
    return covered(Rect(x[0], y[0], x[1], y[1]), metal)


# A region of a bottom plate as its decks grow it, with the additions that
# it owes its place in the plate to (`_grow`).
_Region = tuple[Rect, frozenset[int]]


def _grow(
    reach: Rect,
    parts: Sequence[Rect],
    pool: Sequence[tuple[Rect, int | None]],
    where: Callable[[int], tuple[str, int, int, int, int]],
) -> tuple[list[_Region], list[bool]]:
    """The plate within `reach` as `pool` grows it from `parts`, the parts
    of a bottom plate there: each item is metal of the plate's layer and
    the addition that it is, None for metal drawn before, and `where`
    gives an addition's layer and rectangle. Each item within the reach
    that touches the plate, transitively, is a region of it, owing the
    fewest additions on any path from the plate to it, the item's own
    among them where it is one, so that metal drawn before, which costs
    none, owes nothing where it reaches the plate whatever G13 draws: the
    least fixed point, in which a set shrinks while any path gives a
    smaller one. Two sets as small are told apart by their additions'
    layers and rectangles, never by their places in `pool`, so that the
    regions owe the same whatever the additions' order. Each region is the
    part of an item within the reach, with what it owes, and each item
    whether it grows the plate; a region owed to an addition, withheld,
    may be reached through another, which a reading again finds."""

    def rank(owed: frozenset[int]) -> tuple[int, list[tuple[str, int, int, int, int]]]:
        return len(owed), sorted(where(i) for i in owed)

    inside = [
        _within(rect, reach) if rect.overlaps(reach) else None for rect, _ in pool
    ]
    on_plate = [
        cell is not None and any(cell.touches(part) for part in parts)
        for cell in inside
    ]
    beside: list[list[int]] = [[] for _ in pool]
    for i, cell in enumerate(inside):
        if cell is None:
            continue
        for j in range(i + 1, len(pool)):
            other = inside[j]
            if other is not None and cell.touches(other):
                beside[i].append(j)
                beside[j].append(i)
    owed: list[frozenset[int] | None] = [None] * len(pool)
    changed = True
    while changed:
        changed = False
        for i, (_, owner) in enumerate(pool):
            if inside[i] is None:
                continue
            paths = [frozenset[int]()] if on_plate[i] else []
            paths += [o for j in beside[i] if (o := owed[j]) is not None]
            if not paths:
                continue
            best = min(paths, key=rank)
            if owner is not None:
                best = best | {owner}
            known = owed[i]
            if known is None or rank(best) < rank(known):
                owed[i] = best
                changed = True
    regions: list[_Region] = [(part, frozenset()) for part in parts]
    for cell, o in zip(inside, owed, strict=True):
        if cell is not None and o is not None:
            regions.append((cell, o))
    return regions, [o is not None for o in owed]


def _plate_pairs(
    reach: Rect,
    space: int,
    grid: int,
    pool: Sequence[tuple[Rect, int | None]],
    regions: Sequence[_Region],
    grown: Sequence[bool],
) -> Iterator[frozenset[int]]:
    """The additions that each pair of a piece of other metal and a region
    of the plate within `reach` (`_grow`) that breaks the capacitor's
    `space` owes itself to: the piece's addition, the rest of an item out
    of the plate, the whole item where none of it is plate, and what the
    region owes. A pair that owes nothing is the geometry's before G13,
    which the deck finds whatever G13 draws, and none of G13's to answer;
    a piece that touches the region, or whose gap to it is all metal
    (`_gap_filled`), breaks nothing."""
    metal = [rect for rect, _ in pool]
    for (rect, owner), plate in zip(pool, grown, strict=True):
        for piece in _outside(rect, reach) if plate else [rect]:
            for region, owed in regions:
                involved = owed | {owner} if owner is not None else owed
                if not involved:
                    continue
                dx, dy = _offsets(piece, region)
                if (dx, dy) == (0, 0) or dx * dx + dy * dy >= space * space:
                    continue
                if not _gap_filled(piece, region, metal, grid):
                    yield involved


def _near_plate(room: Room, layer: str, rects: Iterable[Rect], near: _Near) -> bool:
    """Whether `rects`, metal that G13 would add on `layer`, would stand
    nearer a MIM capacitor's bottom plate as its decks grow it than the
    capacitor's space, or would grow the plate nearer metal already drawn
    (`near`), whatever its net: GF180MCU's MIMTM.1 holds every Metal4 1.2
    um from the plate grown 1.06 um from its top plate within the metal
    that touches the top plate, the plate's own net's too
    (decisions/layout_library.md, "A finished cell draws G13's wider metal
    lines ...").

    Within each reach the plate is its parts (`Room.deck_plates`) and the
    metal within the reach that touches them, transitively: of `rects`,
    and of `near`, which holds what G13 added in an earlier round, and
    another proposal's strips where a round's conflict check reads them, so
    that the plate is read as grown by all of them (`_grow`). The metal out
    of the plate, the rest of each shape, keeps the capacitor's space from
    the plate, corner to corner: that of `rects` from the whole plate, that
    of `near` from what `rects` grow it by, through `near`'s metal too
    (`_plate_pairs`). A piece that touches a region of
    the plate is of its metal there, and one whose gap to a region is all
    metal is of one piece with it, as a run from a long leg's foot meets
    the plate that the leg hangs from through the leg (`_gap_filled`), as
    the deck reads them; but a piece that faces a region across open space
    keeps the space from it: a strip that widens one long leg toward
    another would stand within the space of the other's run below the
    reach, and a via's pad wider than the stub that it ends faces the leg
    above beside the stub."""
    rects = tuple(rects)
    for plate in room.deck_plates:
        if plate.layer != layer:
            continue
        space = plate.space
        for reach in dict.fromkeys(reach for _, reach in plate.parts):
            regions = [part for part, r in plate.parts if r == reach]
            # What `near` holds, what G13 added so far or another proposal's
            # strips, and the metal drawn before, which a round's conflict
            # check doesn't give it.
            drawn = [
                s.rect
                for s in room.plate_metal
                if s.layer == layer and s.rect.overlaps(reach.grown(space))
            ]
            existing = list(
                dict.fromkeys(
                    [*drawn, *(s.rect for s in near.near((layer,), reach, space))]
                )
            )
            pool: list[tuple[Rect, int | None]] = [
                *((rect, i) for i, rect in enumerate(rects)),
                *((rect, None) for rect in existing),
            ]
            grown, grows = _grow(
                reach,
                regions,
                pool,
                lambda i: (layer, rects[i].x0, rects[i].y0, rects[i].x1, rects[i].y1),
            )
            for _ in _plate_pairs(reach, space, room.tech.grid, pool, grown, grows):
                return True
    return False


def _plate_breaks(room: Room, added: Sequence[Shape]) -> set[int]:
    """The additions, by their place in `added`, that stand in a violation
    of a MIM capacitor's space between its bottom plate as its decks grow
    it and the other metal of its layer, read on the geometry that G13
    leaves, the metal drawn before (`Room.plate_metal`) and every addition
    alike: the guarantee, where `_near_plate`, which judges each addition
    as it is proposed, among what it reads then, is a filter
    (decisions/layout_library.md, "A finished cell draws G13's wider metal
    lines ..."). Within each reach the plate is its parts and the metal
    within the reach that touches them, transitively, whatever drew it,
    so that an addition grows it through another or through metal drawn
    before, each region owing the additions that it grows through
    (`_grow`); the rest of each shape is other metal, and a piece of it
    that stands nearer a region of the plate than the space, apart from
    it, across a gap that isn't all metal, breaks the rule
    (`_plate_pairs`). Every addition that such a pair owes itself to is
    returned, the piece's and those that grew the region, as two pads
    that want the same room both go without; a pair that owes none is the
    geometry's before G13, which the deck finds whatever G13 draws, and
    none of G13's to answer, nor is metal drawn before ever withheld.
    Withholding an addition that bridged metal to the plate can leave that
    metal out of it, near it, and a region reached through two additions
    owes one of them: the caller reads again until none breaks it. Two
    additions of one layer and rectangle are returned together."""
    broken: set[int] = set()
    grid = room.tech.grid
    for plate in room.deck_plates:
        layer, space = plate.layer, plate.space
        for reach in dict.fromkeys(reach for _, reach in plate.parts):
            window = reach.grown(space)
            pool: list[tuple[Rect, int | None]] = [
                (s.rect, None)
                for s in room.plate_metal
                if s.layer == layer and s.rect.overlaps(window)
            ]
            pool += [
                (s.rect, i)
                for i, s in enumerate(added)
                if s.layer == layer and s.rect.overlaps(window)
            ]
            if all(owner is None for _, owner in pool):
                continue
            parts = [part for part, r in plate.parts if r == reach]
            regions, grown = _grow(
                reach,
                parts,
                pool,
                lambda i: (
                    added[i].layer,
                    added[i].rect.x0,
                    added[i].rect.y0,
                    added[i].rect.x1,
                    added[i].rect.y1,
                ),
            )
            for involved in _plate_pairs(reach, space, grid, pool, regions, grown):
                broken |= involved
    # Additions of one layer and rectangle are one metal, which withholding
    # one of them leaves standing: they go without together, so that which
    # of them a tie of their geometry named changes nothing.
    alike: dict[tuple[str, Rect], list[int]] = defaultdict(list)
    for i, shape in enumerate(added):
        alike[(shape.layer, shape.rect)].append(i)
    return {j for i in broken for j in alike[(added[i].layer, added[i].rect)]}


def _blocker(
    room: Room,
    line: Shape,
    strips: Sequence[Rect],
    near: _Near,
    clearance: int,
    *,
    same_net: bool = True,
) -> str:
    """What stops `strips` beside `line`, "" if nothing does: the room's
    bounds; a shape of another net on the line's layer nearer than the
    clearance, or than its own space where it is wide metal, or than a
    spacing statement keeps them; a cut of another net under the
    strips; or, unless `same_net` is False, a same-net shape that the
    addition would leave a notch or a narrow corner beside; else, where
    the strips stand within a MIM capacitor's space of its bottom plate as
    its decks grow it, of whatever net, that (`PLATE_SPACE`,
    `_near_plate`), last, so that what else stops them keeps its words. Of
    several
    pins, the first by net; of several shapes, the first by net, then
    layer, then the check that it fails (`_stops`), so that neither the
    order of drawing nor a mirror of the cell changes what this names."""
    tech = room.tech
    if not strips:
        return "no addition"
    for gate in room.keep_off:
        if line.net not in gate.nets and any(s.overlaps(gate.rect) for s in strips):
            return "a matched gate that this metal keeps off"
    enlarged = _outer(line.rect, strips)
    if not room.box.contains(enlarged):
        return "the cell's box"
    if room.abutting and abutment.crowded(
        tech,
        [Shape(line.layer, enlarged, line.net)],
        room.box,
        room.abutting,
        room.allowed,
    ):
        return "the margin at an abutting edge"
    pins = sorted(
        pin.net
        for pin in room.pins
        if pin.layer == line.layer
        and pin.net != line.net
        and any(strip.overlaps(pin.rect) for strip in strips)
    )
    if pins:
        return f"{pins[0]}'s pin"
    required = max(
        clearance,
        tech.wide_space(line.layer, min(enlarged.width, enlarged.height)),
    )
    found: list[tuple[str, str, int, str]] = []
    for other in near.near(
        (line.layer, *_cut_layers(tech, line.layer)),
        enlarged,
        _reach(room, line.layer, clearance),
    ):
        why = _stops(room, line, strips, enlarged, required, other, same_net=same_net)
        if why is not None:
            found.append((other.net, other.layer, *why))
    if found:
        return min(found)[3]
    if _near_plate(room, line.layer, strips, near):
        return PLATE_SPACE
    return ""


def _stops(
    room: Room,
    line: Shape,
    strips: Sequence[Rect],
    enlarged: Rect,
    required: int,
    other: Shape,
    *,
    same_net: bool,
) -> tuple[int, str] | None:
    """Whether `other` stops `strips` beside `line` (`_blocker`), with the
    number of the check that it fails, of those that a shape of its net
    and layer may fail, and its reason; None if it doesn't."""
    tech = room.tech
    if other.layer != line.layer:
        if other.net != line.net and any(
            strip.overlaps(other.rect) for strip in strips
        ):
            return 0, f"{other.net}'s {other.layer}"
        return None
    if other.net == line.net:
        if not same_net:
            return None
        if _narrow_corner(enlarged, other.rect) and not _narrow_corner(
            line.rect, other.rect
        ):
            return 0, f"a narrow corner with more of {line.net}"
        # Two pieces of one net that stand apart still keep the layer's
        # space, a notch where they join elsewhere, until the gap between
        # them is filled.
        same_space = max(
            tech.space(line.layer),
            room.capacitor_bases.get((line.layer, line.rect), 0),
            room.capacitor_bases.get((other.layer, other.rect), 0),
        )
        if _apart_at_all(line.rect, other.rect) and _closer(
            enlarged, other.rect, same_space
        ):
            return 1, f"a notch in {line.net}"
        return None
    needed = max(
        required,
        drawn_space(room, line.layer, line.net, other.net),
        tech.wide_space(other.layer, min(other.rect.width, other.rect.height)),
        room.capacitor_bases.get((line.layer, line.rect), 0),
        room.capacitor_bases.get((other.layer, other.rect), 0),
    )
    if _closer(enlarged, other.rect, needed):
        return 0, f"{other.net}'s {other.layer}"
    pair = sorted((line.net, other.net))
    separation = room.separations.get((pair[0], pair[1], line.layer), 0)
    if separation and _apart(enlarged, other.rect) < separation:
        return 1, f"the spacing stated between {pair[0]} and {pair[1]}"
    return None


def _options(
    tech: Tech,
    line: Shape,
    box: Rect,
    amount: int,
) -> tuple[tuple[Rect, ...], ...]:
    """Symmetric splitting first, then a free edge on either side."""
    axis = _axis(line.rect, tech.width(line.layer))
    if axis is None:
        return ()
    low, high = ("left", "right") if axis == "x" else ("bottom", "top")
    grid = tech.grid
    half = amount // (2 * grid) * grid
    extra = amount - 2 * half
    station = line.rect.cx if axis == "x" else line.rect.cy
    midpoint = box.cx if axis == "x" else box.cy
    if extra:
        if station == midpoint:
            # An odd grid step cannot be split on a mirror axis. The
            # smallest even number of grid steps that meets the figure
            # has an exact mirror image.
            half += grid
            extra = 0
        elif station > midpoint:
            half, extra = half + extra, -extra
    split = tuple(
        _strip(line.rect, side, nm)
        for side, nm in ((low, half), (high, half + extra))
        if nm > 0
    )
    if station == midpoint:
        # If only one edge has room, its choice follows the geometry
        # under reflection. If both one-sided choices have room after
        # the split fails, neither has a unique mirror-equivariant answer.
        return (
            split,
            (_strip(line.rect, low, amount),),
            (_strip(line.rect, high, amount),),
        )
    first, second = (high, low) if station > midpoint else (low, high)
    return (
        split,
        (_strip(line.rect, first, amount),),
        (_strip(line.rect, second, amount),),
    )


def _mirror_axes(box: Rect) -> tuple[tuple[str, int], ...]:
    """The axes about which a cell's mirrored shapes stand: its origin's
    vertical, and its box's centre lines."""
    return (("x", 0), ("x", box.cx), ("y", box.cy))


def _stated_axes(box: Rect, images: Mapping[str, str]) -> tuple[tuple[str, int], ...]:
    """The mirror axes (`_mirror_axes`) about which pads and caps take
    their mirror images: none where the nets have no mirror images
    (``images`` empty), as a block that states no symmetry has none, two
    of whose pads may stand mirrored about a centre line by coincidence."""
    return _mirror_axes(box) if images else ()


@dataclass
class _MirrorGroup:
    """Candidates, by number, that mirroring joins (`_mirror_groups`), the
    mirrors that map one of them onto another (`axes`, each an axis and
    its centre), and whether every member's image under each of them is
    a member (`closed`)."""

    numbers: list[int]
    axes: tuple[tuple[str, int], ...]
    closed: bool


def _mirror_groups(
    keys: Sequence[Hashable],
    images: Callable[[int], Iterable[tuple[tuple[str, int], Hashable]]],
) -> list[_MirrorGroup]:
    """The candidates, by number, in the groups that mirroring joins:
    each with every other whose key (`keys`) is one of its images under a
    mirror (`images`, each with its mirror), and with theirs, each group in
    order, in the order of its first member. A group of two is a mirrored
    pair, and a group of four at the corners of a rectangle closed under
    both mirrors; a group that isn't closed, as three of those four, pairs
    its members only by choosing among them, which an order or a mirror of
    the cell would choose otherwise."""
    at: dict[Hashable, list[int]] = defaultdict(list)
    for number, key in enumerate(keys):
        at[key].append(number)
    parent = list(range(len(keys)))

    def root(number: int) -> int:
        while parent[number] != number:
            number = parent[number]
        return number

    mirrors = [list(images(number)) for number in range(len(keys))]
    for number in range(len(keys)):
        for _, image in mirrors[number]:
            for other in at.get(image, ()):
                if other != number:
                    low, high = sorted((root(number), root(other)))
                    parent[high] = low
    joined: dict[int, list[int]] = defaultdict(list)
    for number in range(len(keys)):
        joined[root(number)].append(number)
    groups: list[_MirrorGroup] = []
    for numbers in sorted(joined.values(), key=lambda group: group[0]):
        members = set(numbers)
        axes = sorted(
            {
                axis
                for number in numbers
                for axis, image in mirrors[number]
                if any(o != number and o in members for o in at.get(image, ()))
            }
        )
        closed = all(
            any(o in members for o in at.get(image, ()))
            for number in numbers
            for axis, image in mirrors[number]
            if axis in axes
        )
        groups.append(_MirrorGroup(numbers, tuple(axes), closed))
    return groups


def _pair(
    shape: Shape,
    candidates: Collection[Shape],
    net_images: Mapping[str, str],
    box: Rect,
) -> tuple[Shape, str, int] | None:
    """A geometric mirror image of `shape` among `candidates`, on its
    net's mirror image, about one of the cell's mirror axes."""
    image = net_images.get(shape.net)
    if image is None:
        return None
    for axis, center in _mirror_axes(box):
        reflected = _mirror(shape.rect, axis, center)
        for other in sorted(candidates, key=_shape_key):
            if (
                other != shape
                and other.layer == shape.layer
                and other.net == image
                and other.rect == reflected
            ):
                return other, axis, center
    return None


def _related(a: Shape, b: Shape, tech: Tech) -> bool:
    """Whether two least-width lines of different nets run beside each
    other, as matched members' private routes do: along one axis, at
    most three spaces apart, beside each other for 1 um or more, and
    each at least three quarters of the other's length."""
    if a.net == b.net or a.layer != b.layer:
        return False
    axis = _axis(a.rect, tech.width(a.layer))
    if axis is None or _axis(b.rect, tech.width(b.layer)) != axis:
        return False
    if axis == "x":
        apart = max(0, b.rect.x0 - a.rect.x1, a.rect.x0 - b.rect.x1)
        together = min(a.rect.y1, b.rect.y1) - max(a.rect.y0, b.rect.y0)
        lengths = (a.rect.height, b.rect.height)
    else:
        apart = max(0, b.rect.y0 - a.rect.y1, a.rect.y0 - b.rect.y1)
        together = min(a.rect.x1, b.rect.x1) - max(a.rect.x0, b.rect.x0)
        lengths = (a.rect.width, b.rect.width)
    return (
        0 < apart <= 3 * tech.space(a.layer)
        and together >= 1000
        and 4 * min(lengths) >= 3 * max(lengths)
    )


def _parallel_partner(
    line: Shape,
    candidates: Collection[Shape],
    matched_nets: Collection[str],
    tech: Tech,
) -> tuple[Shape, str, int] | None:
    """The one nearest matched line beside `line` (`_related`), with the
    axis between them and its centre; None where none is, or two are as
    near."""
    axis = _axis(line.rect, tech.width(line.layer))
    if axis is None:
        return None
    matches: list[tuple[int, Shape]] = []
    for other in candidates:
        if other.net not in matched_nets or not _related(line, other, tech):
            continue
        matches.append((_apart(line.rect, other.rect), other))
    matches.sort(key=lambda entry: (entry[0], _shape_key(entry[1])))
    if not matches or (len(matches) > 1 and matches[0][0] == matches[1][0]):
        return None
    other = matches[0][1]
    center = (
        (line.rect.cx + other.rect.cx) // 2
        if axis == "x"
        else (line.rect.cy + other.rect.cy) // 2
    )
    return other, axis, center


def _matched_group(
    line: Shape,
    candidates: Collection[Shape],
    matched_nets: Collection[str],
    images: Mapping[str, str],
    box: Rect,
    tech: Tech,
) -> tuple[Shape, ...]:
    """`line` with every line that its matched nets' routes reach, beside
    it (`_related`) or as its mirror image, and theirs in turn, in a
    canonical order, whatever order `candidates` are in."""
    group = {line}
    pending = [line]
    while pending:
        owner = pending.pop()
        near = {
            other
            for other in candidates
            if other.net in matched_nets and _related(owner, other, tech)
        }
        mirrored = _pair(owner, candidates, images, box)
        if mirrored is not None:
            near.add(mirrored[0])
        for other in sorted(near - group, key=_shape_key):
            group.add(other)
            pending.append(other)
    return tuple(sorted(group, key=_shape_key))


def _paired_strips(
    line: Shape, other: Shape, strips: Sequence[Rect], axis: str
) -> tuple[Rect, ...]:
    """The same added widths on the other member's reflected edges."""
    result: list[Rect] = []
    for strip in strips:
        if axis == "x":
            side = "right" if strip.x1 <= line.rect.x0 else "left"
            nm = strip.width
        else:
            side = "top" if strip.y1 <= line.rect.y0 else "bottom"
            nm = strip.height
        result.append(_strip(other.rect, side, nm))
    return tuple(result)


def _pitch_neighbor(line: Shape, originals: Sequence[Shape], tech: Tech) -> bool:
    """Whether the line stands at least pitch beside a parallel run."""
    if line.layer not in tech.metals[:5]:
        return False
    axis = _axis(line.rect, tech.width(line.layer))
    if axis is None:
        return False
    gap = tech.space(line.layer)
    for other in originals:
        if other == line or other.layer != line.layer:
            continue
        a, b = line.rect, other.rect
        if axis == "x":
            beside = b.x0 - a.x1 == gap or a.x0 - b.x1 == gap
            together = min(a.y1, b.y1) - max(a.y0, b.y0)
        else:
            beside = b.y0 - a.y1 == gap or a.y0 - b.y1 == gap
            together = min(a.x1, b.x1) - max(a.x0, b.x0)
        if beside and together >= 1000:
            return True
    return False


def _supported_gaps(
    line: Shape, strip: Rect, obstacles: Sequence[Shape]
) -> tuple[Rect, ...]:
    """Uncovered stretches between metal already as wide as `strip`.

    Ending an addition at existing wide metal or at the line's end
    introduces no new width step. Shorter stretches are left alone.
    """
    vertical = line.rect.height > line.rect.width
    low = strip.y0 if vertical else strip.x0
    high = strip.y1 if vertical else strip.x1
    covered_spans = sorted(
        (
            max(low, r.y0 if vertical else r.x0),
            min(high, r.y1 if vertical else r.x1),
        )
        for shape in obstacles
        if shape.layer == line.layer and shape.net == line.net
        for r in (shape.rect,)
        if (
            r.x0 <= strip.x0 and strip.x1 <= r.x1
            if vertical
            else r.y0 <= strip.y0 and strip.y1 <= r.y1
        )
        and (r.y1 > low and r.y0 < high if vertical else r.x1 > low and r.x0 < high)
    )
    if not covered_spans:
        return ()
    merged: list[tuple[int, int]] = []
    for start, stop in covered_spans:
        if merged and start <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(stop, merged[-1][1]))
        else:
            merged.append((start, stop))
    gaps: list[Rect] = []
    cursor = low
    for start, stop in (*merged, (high, high)):
        if start - cursor >= 1000:
            gaps.append(
                Rect(strip.x0, cursor, strip.x1, start)
                if vertical
                else Rect(cursor, strip.y0, start, strip.y1)
            )
        cursor = max(cursor, stop)
    return tuple(gaps)


def _partial_widening(
    room: Room, line: Shape, near: _Near, amount: int
) -> tuple[Rect, ...]:
    """Fill one supported stretch when the whole line cannot widen."""
    tech = room.tech
    vertical = line.rect.height > line.rect.width
    own = [s for s in near.near((line.layer,), line.rect, amount) if s.net == line.net]
    choices: list[Rect] = []
    for strips in _options(tech, line, room.box, amount):
        if len(strips) != 1:
            continue
        for strip in _supported_gaps(line, strips[0], own):
            local = Shape(
                line.layer,
                Rect(line.rect.x0, strip.y0, line.rect.x1, strip.y1)
                if vertical
                else Rect(strip.x0, line.rect.y0, strip.x1, line.rect.y1),
                line.net,
                line.source,
            )
            if not _blocker(
                room, local, (strip,), near, tech.space(line.layer) + amount
            ):
                choices.append(strip)
    if not choices:
        return ()
    length = max(r.height if vertical else r.width for r in choices)
    winners = [r for r in choices if (r.height if vertical else r.width) == length]
    return (winners[0],) if len(winners) == 1 else ()


@dataclass(frozen=True)
class _Unit:
    """Lines that widen alike or not at all: one line; a line and its
    mirror image (about `axis` at `center`) or its matched partner beside
    it (`parallel`); or a matched group of three or more (`group`), each
    member split alike."""

    lines: tuple[Shape, ...]
    axis: str = ""
    center: int = 0
    parallel: bool = False
    group: bool = False


@dataclass(frozen=True)
class _Attempt:
    """One way to widen a unit: its addition, the space that it keeps
    (`clearance`) and, by member, its strips; or, for a line on the
    cell's mirror axis, its two sides alone (`either`), of which it takes
    one only if the other has no room; or a stretch of it (`partial`)."""

    addition: int
    clearance: int
    strips: tuple[tuple[Rect, ...], ...] = ()
    either: tuple[tuple[Rect, ...], tuple[Rect, ...]] | None = None
    partial: bool = False


@dataclass(frozen=True)
class _Choice:
    """A unit's proposed attempt in a round, its index among the unit's
    attempts and the strips by member that it adds."""

    unit: _Unit
    index: int
    attempt: _Attempt
    strips: tuple[tuple[Rect, ...], ...]


def _attempts(
    tech: Tech, unit: _Unit, box: Rect, originals: Sequence[Shape]
) -> list[_Attempt]:
    """A unit's ways to widen, the most preferred first: the whole figure,
    then, where every member stands beside a line at the least space, each
    smaller grid step; each a split, then one side or the other (a group
    splits alone); then, for a line alone without such a neighbour, a
    supported stretch of it (`_partial_widening`)."""
    lead = unit.lines[0]
    target = tech.relaxed_width(lead.layer)
    assert target is not None
    delta = target - tech.width(lead.layer)
    beside = all(_pitch_neighbor(line, originals, tech) for line in unit.lines)
    additions = range(delta, 0, -tech.grid) if beside else (delta,)
    axis = _axis(lead.rect, tech.width(lead.layer))
    on_center = (lead.rect.cx == box.cx) if axis == "x" else (lead.rect.cy == box.cy)
    result: list[_Attempt] = []
    for addition in additions:
        # A parallel line at the least space takes a grid step even where
        # the whole figure does not fit, as a PDK's guideline for such
        # pairs asks. Only the whole figure claims that density is free,
        # and so keeps the relaxed space too.
        clearance = tech.space(lead.layer) + (delta if addition == delta else 0)
        if unit.group:
            result.append(
                _Attempt(
                    addition,
                    clearance,
                    tuple(
                        _options(tech, line, box, addition)[0] for line in unit.lines
                    ),
                )
            )
            continue
        options = _options(tech, lead, box, addition)
        for index, strips in enumerate(options):
            if len(unit.lines) == 2:
                other = unit.lines[1]
                opposite = (
                    _paired_strips(lead, other, strips, unit.axis)
                    if unit.parallel
                    else tuple(_mirror(s, unit.axis, unit.center) for s in strips)
                )
                result.append(_Attempt(addition, clearance, (strips, opposite)))
            elif on_center and index == 1:
                result.append(
                    _Attempt(addition, clearance, either=(options[1], options[2]))
                )
                break
            else:
                result.append(_Attempt(addition, clearance, (strips,)))
    if len(unit.lines) == 1 and not beside:
        result.append(_Attempt(delta, tech.space(lead.layer) + delta, partial=True))
    return result


def _try(
    room: Room, unit: _Unit, attempt: _Attempt, near: _Near
) -> tuple[tuple[tuple[Rect, ...], ...] | None, str]:
    """The strips by member that `attempt` adds where `near` leaves room,
    or None and why not."""
    if attempt.partial:
        strips = _partial_widening(room, unit.lines[0], near, attempt.addition)
        return ((strips,), "") if strips else (None, "no supported stretch")
    if attempt.either is not None:
        line = unit.lines[0]
        sides = [
            strips
            for strips in attempt.either
            if not _blocker(room, line, strips, near, attempt.clearance)
        ]
        if len(sides) == 2:
            return None, AMBIGUOUS
        if not sides:
            return None, _blocker(
                room, line, attempt.either[0], near, attempt.clearance
            )
        return (sides[0],), ""
    for line, strips in zip(unit.lines, attempt.strips, strict=True):
        why = _blocker(room, line, strips, near, attempt.clearance)
        if why:
            return None, why
    # The members' additions keep their room from one another too.
    for i, (line, strips) in enumerate(zip(unit.lines, attempt.strips, strict=True)):
        others = _Near(
            Shape(other.layer, strip, other.net)
            for j, (other, extra) in enumerate(
                zip(unit.lines, attempt.strips, strict=True)
            )
            if j != i
            for strip in extra
        )
        if _blocker(room, line, strips, others, attempt.clearance):
            return None, "the addition beside its own mirror or partner"
    return attempt.strips, ""


def _conflict(room: Room, a: _Choice, b: _Choice) -> bool:
    """Whether two units' additions, each with room alone, stand too
    near each other."""
    for one, other in ((a, b), (b, a)):
        theirs = _Near(
            Shape(line.layer, strip, line.net)
            for line, strips in zip(other.unit.lines, other.strips, strict=True)
            for strip in strips
        )
        for line, strips in zip(one.unit.lines, one.strips, strict=True):
            if _blocker(room, line, strips, theirs, one.attempt.clearance):
                return True
    return False


def _contested(room: Room, proposals: Sequence[_Choice]) -> set[_Unit]:
    """The units whose proposed additions stand too near another's."""
    index = _Near()
    owners: list[int] = []
    for number, choice in enumerate(proposals):
        for line, strips in zip(choice.unit.lines, choice.strips, strict=True):
            for strip in strips:
                index.add(Shape(line.layer, strip, line.net))
                owners.append(number)
    found: set[_Unit] = set()
    for number, choice in enumerate(proposals):
        nearby: set[int] = set()
        for line, strips in zip(choice.unit.lines, choice.strips, strict=True):
            for i in index.indices(
                (line.layer,),
                _outer(line.rect, strips),
                _reach(room, line.layer, choice.attempt.clearance),
            ):
                if owners[i] > number:
                    nearby.add(owners[i])
        for other in sorted(nearby):
            if _conflict(room, choice, proposals[other]):
                found.update((choice.unit, proposals[other].unit))
    return found


def _units(
    tech: Tech,
    candidates: Sequence[Shape],
    images: Mapping[str, str],
    matched_nets: Collection[str],
    guarded: Collection[str],
    box: Rect,
) -> tuple[list[_Unit], dict[Shape, str]]:
    """The candidates as units, in a canonical order, and the lines of a
    guarded net left alone for want of a mirror image or a partner, each
    with why."""
    unassigned = set(candidates)
    units: list[_Unit] = []
    alone: dict[Shape, str] = {}
    for line in candidates:
        if line not in unassigned:
            continue
        if line.net in matched_nets:
            group = _matched_group(line, unassigned, matched_nets, images, box, tech)
            if len(group) >= 3:
                unassigned.difference_update(group)
                units.append(_Unit(group, group=True))
                continue
        unassigned.discard(line)
        partner = _pair(line, unassigned, images, box)
        parallel = False
        if partner is None and line.net in matched_nets:
            partner = _parallel_partner(line, unassigned, matched_nets, tech)
            parallel = partner is not None
        if partner is None:
            if line.net in guarded:
                alone[line] = NO_PARTNER if line.net in matched_nets else NO_IMAGE
            else:
                units.append(_Unit((line,)))
            continue
        other, axis, center = partner
        unassigned.discard(other)
        units.append(_Unit((line, other), axis, center, parallel))
    return units, alone


def _failed(
    unit: _Unit, line: Shape, flags: Collection[str], blocker: str, roomy: bool
) -> str:
    """Why `line`, of a unit that no attempt widened, stays at the least
    width: two units that wanted the same room, an ambiguous side on the
    mirror axis, the rest of its unit's want of room where it had room
    itself in some attempt (`roomy`), else what first stopped it."""
    if CONTESTED in flags:
        return CONTESTED
    if AMBIGUOUS in flags:
        return AMBIGUOUS
    if len(unit.lines) > 1 and roomy:
        return GROUP_BLOCKED if unit.group or unit.parallel else IMAGE_BLOCKED
    if unit.group:
        return f"{GROUP_SPLIT}: {blocker}" if blocker else GROUP_SPLIT
    return f"no room: {blocker}" if blocker else "no room"


def widen_lines(
    cell: Cell,
    tech: Tech,
    obstacles: Sequence[Shape],
    *,
    abutting: Collection[Edge] = (),
    allowed: Mapping[Edge, Sequence[Shape]] | None = None,
    net_images: Mapping[str, str] | None = None,
    matched_nets: Collection[str] = (),
    separations: Mapping[tuple[str, str, str], int] | None = None,
    keep_off: Sequence[KeepOff] = (),
    least_widths: Sequence[LeastWidths] = (),
    outcomes: list[WidthOutcome] | None = None,
    least_spaces: Sequence[LeastSpaces] = (),
) -> list[Widening]:
    """Add relaxed metal beside `cell`'s least-width lines where they and
    any required mirror fit among `obstacles`, the cell's shapes and its
    children's, and append to `outcomes` why each line not widened by the
    whole figure isn't.

    `net_images` maps a schematic's paired nets. A line of a paired or
    matched net (`matched_nets`, a matched member's own) is left at its
    least width unless its drawn mirror, or every line of its matched
    group, can take the same addition. The lines are decided in rounds:
    in each, every undecided unit proposes its most preferred way that
    has room among the shapes so far, and those whose additions stand
    clear of every other's take them; two that don't both move on to
    their next ways, so that neither the order of drawing nor a mirror
    of the cell changes what is added. The caller runs this once on each
    cell, after all its own drawing and its child cells have finished.
    """
    if not tech.rules.HasField("relaxed_line_width_percent"):
        return []
    box = cell.bbox
    obstacles = _in_order(obstacles)
    originals = _in_order(cell.shapes)
    candidates = least_width_lines(tech, originals)
    room = Room(
        tech,
        box,
        cell.pins,
        abutting,
        allowed or {},
        separations or {},
        keep_off,
        capacitor_spacing(tech, obstacles),
        least_spaces,
        *grown_plates(tech, obstacles),
    )
    images = net_images or {}
    guarded = set(matched_nets) | {net for net, image in images.items() if image != net}
    units, alone = _units(tech, candidates, images, matched_nets, guarded, box)
    reasons: dict[Shape, str] = dict(alone)
    # The lines that stand as one, the same metal of one net that two
    # drawings drew, a `pass_through`'s copy of a placed cell's pin on the
    # cell's own line: a unit takes the first, as a shape's equality
    # leaves out its drawing, and each line keeps its own, and its own
    # outcome.
    owners: dict[Shape, list[Shape]] = {}
    for line in candidates:
        owners.setdefault(line, []).append(line)

    def stated(line: Shape) -> bool:
        # A statement of the cell's covers its own lines alone, never one
        # that another drawing drew, by the scope that the line carries
        # (`Shape.scope`): the metal is stated only where each drawing that
        # drew a line of it states it, as the cell's own alone can.
        return all(
            not own.scope
            and any(
                (not s.nets or own.net in s.nets)
                and (not s.layers or own.layer in s.layers)
                for s in least_widths
            )
            for own in owners.get(line, [line])
        )

    pending: dict[_Unit, int] = {}
    attempts: dict[_Unit, list[_Attempt]] = {}
    flags: dict[_Unit, set[str]] = {}
    # What first stopped each line, and the lines that had room themselves
    # in an attempt that the rest of their unit lacked room for.
    first_blocker: dict[Shape, str] = {}
    roomy: set[Shape] = set()
    for unit in units:
        if any(stated(line) for line in unit.lines):
            for line in unit.lines:
                reasons[line] = STATED if stated(line) else UNIT_STATED
            continue
        pending[unit] = 0
        attempts[unit] = _attempts(tech, unit, box, originals)
        flags[unit] = set()
    near = _Near(obstacles)
    result: list[Widening] = []
    # The proposals that each round takes, drawn once every round is done.
    accepted: list[_Choice] = []
    while pending:
        proposals: list[_Choice] = []
        for unit in list(pending):
            index = pending[unit]
            choice = None
            while index < len(attempts[unit]):
                attempt = attempts[unit][index]
                strips, why = _try(room, unit, attempt, near)
                if strips is not None:
                    choice = _Choice(unit, index, attempt, strips)
                    break
                if why == AMBIGUOUS:
                    flags[unit].add(AMBIGUOUS)
                if len(unit.lines) == 1:
                    first_blocker.setdefault(unit.lines[0], why)
                else:
                    for line, extra in zip(unit.lines, attempt.strips, strict=True):
                        own = _blocker(room, line, extra, near, attempt.clearance)
                        if own:
                            first_blocker.setdefault(line, own)
                        else:
                            roomy.add(line)
                index += 1
            pending[unit] = index
            if choice is None:
                del pending[unit]
                for line in unit.lines:
                    reasons[line] = _failed(
                        unit,
                        line,
                        flags[unit],
                        first_blocker.get(line, ""),
                        line in roomy,
                    )
                continue
            proposals.append(choice)
        contested = _contested(room, proposals)
        for choice in proposals:
            unit = choice.unit
            if unit in contested:
                pending[unit] = choice.index + 1
                flags[unit].add(CONTESTED)
                continue
            del pending[unit]
            accepted.append(choice)
            for line, strips in zip(unit.lines, choice.strips, strict=True):
                for strip in strips:
                    near.add(Shape(line.layer, strip, line.net, line.source, True))
    # The strips that, on the finished geometry, break a MIM capacitor's
    # space from its bottom plate as its decks grow it go without, each
    # with its unit, as a unit widens alike or not at all (`_plate_breaks`),
    # again until none does: each round withholds a unit, or ends.
    withheld: set[_Unit] = set()
    for _ in range(len(accepted) + 1):
        added: list[Shape] = []
        by: list[_Unit] = []
        for choice in accepted:
            if choice.unit in withheld:
                continue
            for line, strips in zip(choice.unit.lines, choice.strips, strict=True):
                for strip in strips:
                    added.append(Shape(line.layer, strip, line.net))
                    by.append(choice.unit)
        broken = {by[k] for k in _plate_breaks(room, added)}
        if not broken:
            break
        withheld |= broken
    for choice in accepted:
        unit, attempt = choice.unit, choice.attempt
        if unit in withheld:
            for line in unit.lines:
                reasons[line] = f"no room: {PLATE_SPACE}"
            continue
        for line, strips in zip(unit.lines, choice.strips, strict=True):
            for strip in strips:
                cell.add(line.layer, strip, line.net, line.source, relaxed_strip=True)
            result.append(Widening(line, strips, attempt.addition, attempt.partial))
            target = tech.relaxed_width(line.layer)
            assert target is not None
            if attempt.partial:
                reasons[line] = PARTIAL
            elif attempt.addition < target - tech.width(line.layer):
                reasons[line] = STEP
    if outcomes is not None:
        outcomes.extend(
            WidthOutcome(line, reasons[line]) for line in candidates if line in reasons
        )
    return result


def full_width_room(
    tech: Tech,
    line: Shape,
    obstacles: Sequence[Shape] | _Near,
    room: Room,
) -> bool:
    """Whether `line` has room for the whole relaxed figure among
    `obstacles`, split or on either side alone, whatever pairing or
    matching would ask of it."""
    target = tech.relaxed_width(line.layer)
    if target is None or _axis(line.rect, tech.width(line.layer)) is None:
        return False
    near = obstacles if isinstance(obstacles, _Near) else _Near(_in_order(obstacles))
    delta = target - tech.width(line.layer)
    return any(
        not _blocker(room, line, strips, near, tech.space(line.layer) + delta)
        for strips in _options(tech, line, room.box, delta)
    )


def room_findings(
    tech: Tech,
    lines: Sequence[Shape],
    widenings: Sequence[Widening],
    outcomes: Sequence[WidthOutcome],
    finished: Sequence[Shape],
    room: Room,
    least_widths: Sequence[LeastWidths] = (),
) -> list[G13Line]:
    """G13's check: each of `lines`, a cell's least-width lines as it drew
    them, that the finished cell (`finished`, its shapes and its
    children's) leaves below the whole relaxed figure although it has
    room for it (`full_width_room`), apart from the width pass's pairing
    and matching. Each names what explains it: the block's `least_widths`
    statement that covers it (`STATED`), else the pass's outcome for it
    (`OUTCOME`), else nothing, which the sign-off fails."""
    completed = {
        widening.line
        for widening in widenings
        if not widening.partial
        and widening.nm
        >= (tech.relaxed_width(widening.line.layer) or 0)
        - tech.width(widening.line.layer)
    }
    # By its line and the drawing that drew it, so that the outcome of a
    # line of one drawing's explains no other drawing's line that stands
    # on it (`Shape`'s equality leaves the drawing out).
    answers = {
        (outcome.line, outcome.line.scope): outcome.reason for outcome in outcomes
    }
    near = _Near(_in_order(finished))
    result: list[G13Line] = []
    for line in sorted(lines, key=_shape_key):
        if line in completed or not full_width_room(tech, line, near, room):
            continue
        target = tech.relaxed_width(line.layer)
        assert target is not None
        # As the width pass, a statement of the cell's explains its own
        # lines alone, by the scope that a line carries.
        statement = next(
            (
                s
                for s in least_widths
                if not line.scope
                and (not s.nets or line.net in s.nets)
                and (not s.layers or line.layer in s.layers)
            ),
            None,
        )
        drawn = tech.width(line.layer) + max(
            (w.nm for w in widenings if w.line == line and not w.partial),
            default=0,
        )
        answer = answers.get((line, line.scope))
        if statement is not None:
            result.append(G13Line(line, target, drawn, STATED, statement.why))
        elif answer is not None:
            result.append(G13Line(line, target, drawn, OUTCOME, answer))
        else:
            result.append(G13Line(line, target, drawn))
    return result


def end_pad_candidates_at_cut(
    tech: Tech, cut: Shape, shapes: Sequence[Shape]
) -> list[tuple[Shape, Shape]]:
    """The ends of narrow lines at `cut`, as the PDK's end-pad guideline
    reads them, on the conductors that it names for the cut
    (`Tech.end_pad_layers`), each with the pad that it asks for there:
    the end of a line at most twice the cut's width, widened by the cut's
    end enclosure on each side, and about the cut. The reading is the crate
    `end_pads`' (`Tech.end_pad_candidates`), which the routing lowering's
    rooms of the end pads read too (decisions/routing.md, "The
    lowering keeps the room of the end pad ...")."""
    result: list[tuple[Shape, Shape]] = []
    for layer in tech.end_pad_layers(cut.layer):
        connected = [
            shape.rect
            for shape in shapes
            if shape.layer == layer and shape.net == cut.net
        ]
        for line, pad in tech.end_pad_candidates(cut.layer, cut.rect, layer, connected):
            result.append((Shape(layer, line, cut.net), Shape(layer, pad, cut.net)))
    return result


def draws_end(metal: Rect, line: Rect, cut: Rect) -> bool:
    """Whether `metal` is of the metal from which the end-pad reading takes
    `line`, the end of a narrow line at `cut` as it gives it
    (`end_pad_candidates_at_cut`): it stands at the line's far station,
    past the cut along the line, across the line's span there (end_pads.rs'
    `span_at`). The drawing that drew such metal draws the end; one whose
    metal only meets the cut, a via's landing or a pad, doesn't."""
    if line.height > line.width:
        station = line.y0 if line.y0 < cut.y0 else line.y1
        return metal.y0 <= station < metal.y1 and (
            metal.x0 < line.x1 and line.x0 < metal.x1
        )
    station = line.x0 if line.x0 < cut.x0 else line.x1
    return metal.x0 <= station < metal.x1 and (
        metal.y0 < line.y1 and line.y0 < metal.y1
    )


def _between(a: Rect, b: Rect) -> Rect | None:
    """The room between two rectangles that stand apart: across their gap
    over the run along which they face each other, or the box between
    their nearest corners; None where it has no area."""
    dx, dy = _offsets(a, b)
    x0, x1 = (
        (min(a.x1, b.x1), max(a.x0, b.x0)) if dx else (max(a.x0, b.x0), min(a.x1, b.x1))
    )
    y0, y1 = (
        (min(a.y1, b.y1), max(a.y0, b.y0)) if dy else (max(a.y0, b.y0), min(a.y1, b.y1))
    )
    return Rect(x0, y0, x1, y1) if x0 < x1 and y0 < y1 else None


def _same_space(room: Room, a: Shape, b: Shape) -> int:
    """The space that two shapes of one net keep where they stand apart:
    their layer's, or its wide metal's, or a capacitor's bottom plate's."""
    tech = room.tech
    return max(
        tech.space(a.layer),
        tech.wide_space(a.layer, min(a.rect.width, a.rect.height)),
        tech.wide_space(b.layer, min(b.rect.width, b.rect.height)),
        room.capacitor_bases.get((a.layer, a.rect), 0),
        room.capacitor_bases.get((b.layer, b.rect), 0),
    )


def _notched(room: Room, a: Shape, b: Shape, metal: Sequence[Rect]) -> bool:
    """Whether two shapes of one net on a layer leave a notch between them,
    as the PDK's space rule reads one: apart, nearer than the layer's
    space, and the room between them not wholly covered by `metal`, the
    net's metal there, which would join them."""
    if not _apart_at_all(a.rect, b.rect) or not _closer(
        a.rect, b.rect, _same_space(room, a, b)
    ):
        return False
    between = _between(a.rect, b.rect)
    return between is None or not covered(between, metal)


def _same_near(room: Room, shapes: Iterable[Shape], near: _Near) -> list[Shape]:
    """The shapes `near` that are of the net of `shapes` and on their
    layer, within the reach of a notch of theirs, in a canonical order."""
    found: set[Shape] = set()
    for shape in shapes:
        reach = _reach(room, shape.layer, room.tech.space(shape.layer))
        found.update(
            other
            for other in near.near((shape.layer,), shape.rect, reach)
            if other.net == shape.net
        )
    return sorted(found, key=_shape_key)


def _over_gate(shape: Shape, near: _Near) -> bool:
    """Whether `shape` stands over a transistor's gate, poly over
    diffusion, of its cell or a child's."""
    for poly in near.near(("poly",), shape.rect, 0):
        if not poly.rect.overlaps(shape.rect):
            continue
        for diff in near.near(("diff",), shape.rect, 0):
            r = diff.rect
            if r.overlaps(shape.rect) and r.overlaps(poly.rect):
                x0 = max(r.x0, poly.rect.x0, shape.rect.x0)
                x1 = min(r.x1, poly.rect.x1, shape.rect.x1)
                y0 = max(r.y0, poly.rect.y0, shape.rect.y0)
                y1 = min(r.y1, poly.rect.y1, shape.rect.y1)
                if x0 < x1 and y0 < y1:
                    return True
    return False


def _poly_blocked(room: Room, shape: Shape, near: _Near) -> bool:
    """Whether a poly shape stands nearer to diffusion or a tap than the
    space at which the layout draws poly from them (`Tech.drawn_space`,
    GF180MCU's DFM.7 and DFM.8 beyond the PDK's least, but where a block
    keeps the rows' poly at the least), or covers either, which would make
    a gate."""
    tech = room.tech
    if shape.layer != "poly":
        return False
    for layer in ("diff", "tap"):
        if not tech.has(layer):
            continue
        space = tech.drawn_space("poly", layer)
        if any(
            _closer(shape.rect, other.rect, space)
            for other in near.near((layer,), shape.rect, space)
        ):
            return True
    return False


def _pieces(
    joined: _Joined, drawn: Sequence[Shape], existing: Sequence[Shape]
) -> Callable[[Shape], Shape]:
    """Each of `drawn`'s and `existing`'s shapes' piece of their net's
    metal on the layer, with `drawn` drawn: the pieces of `joined` that a
    drawn shape touches are one with it, and so are the drawn shapes that
    touch one another; each piece by the least of its shapes by
    `_shape_key`, the first of two that it ties. Computed in Rust
    (joined.rs)."""
    return _core.Pieces(joined._joined, drawn, existing).find


def _notch_fill(
    room: Room, new: Sequence[Shape], near: _Near, joined: _Joined
) -> tuple[tuple[Shape, ...], str]:
    """The fill of each net's metal that closes the notches that `new`,
    shapes to be drawn, would leave beside their net's metal on their
    layer `near` them and between one another, with "", or no fill and why
    none closes them, a clause that follows `NOTCH`. Each notch is
    filled with the room between its two shapes where they face each
    other across the gap, over a run at least as wide as the layer's least
    width, which the merged metal then keeps, as the lowering fills two
    routed shapes' gap; a notch at a corner, or over a shorter run, isn't,
    nor is one between pieces of the net that the layer doesn't join
    (`joined`), which only other layers join, as a fill would join them
    on this layer too.
    The nearest notches are filled first, all those as near at once, each
    fill covering what one farther would, so that the order of the shapes
    and a mirror of them change nothing. A fill that leaves a notch of its
    own is filled once more. The fill keeps every other net's space, pins,
    cuts and gates, as a pad does, and the space from the other nets'
    shapes of `new` and their fills, and makes no narrow corner with its
    net's metal. Nor does it join a capacitor's bottom plate, which would
    put the cuts on the metal that it joins on the plate, where a PDK may
    let only the plate's own land, nor stand over a transistor's gate,
    whose cover a matched group's members may need alike, which a cell
    can't tell of its children's."""
    tech = room.tech
    if not new:
        return (), ""
    nets: dict[tuple[str, str], list[Shape]] = defaultdict(list)
    for shape in new:
        nets[(shape.layer, shape.net)].append(shape)
    if len(nets) > 1:
        each: list[Shape] = []
        for key in sorted(nets):
            fills, why = _notch_fill(room, nets[key], near, joined)
            if why:
                return (), why
            each.extend(fills)
        for fill in each:
            others = _Near(s for s in (*new, *each) if s.net != fill.net)
            why = _blocker(
                room, fill, (fill.rect,), others, tech.space(fill.layer), same_net=False
            )
            if why:
                return (), FILL_PLATE_SPACE if why == PLATE_SPACE else FILL_ROOM
        return tuple(each), ""
    layer, net = new[0].layer, new[0].net
    fills: list[Shape] = []
    for attempt in range(3):
        drawn = [*new, *fills]
        existing = [s for s in _same_near(room, drawn, near) if s not in drawn]
        piece = _pieces(joined, drawn, existing)

        # The pairs of shapes that may leave a notch, by how near they
        # stand: the square of the distance between them.
        found: dict[int, list[tuple[Shape, Shape]]] = defaultdict(list)
        for i, shape in enumerate(drawn):
            for other in (*drawn[i + 1 :], *existing):
                dx, dy = _offsets(shape.rect, other.rect)
                found[dx * dx + dy * dy].append((shape, other))
        added = False
        for distance in sorted(found):
            metal = [s.rect for s in (*existing, *drawn, *fills)]
            gaps: dict[Rect, None] = {}
            for shape, other in found[distance]:
                if not _notched(room, shape, other, metal):
                    continue
                between = _between(shape.rect, other.rect)
                dx, dy = _offsets(shape.rect, other.rect)
                if piece(shape) != piece(other):
                    return (), FILL_APART
                if between is None or (dx and dy):
                    return (), CORNER_NOTCH
                if (between.height if dx else between.width) < tech.width(layer):
                    return (), NARROW_NOTCH
                gaps[between] = None
            for gap in sorted(gaps, key=lambda r: (r.x0, r.y0, r.x1, r.y1)):
                fills.append(Shape(layer, gap, net, relaxed_strip=True))
                added = True
        if not added:
            break
        if attempt == 2:
            return (), FILL_NOTCH
    existing = _same_near(room, fills, near)
    # A MIM plate's space is the fill's last reason, after every other, as
    # it is a line's and a pad's.
    plate = False
    for fill in fills:
        if any(
            (other.layer, other.rect) in room.capacitor_bases
            and other.rect.touches(fill.rect)
            for other in existing
        ):
            return (), FILL_PLATE
        if any(_narrow_corner(fill.rect, other.rect) for other in existing):
            return (), FILL_NECK
        why = _blocker(
            room, fill, (fill.rect,), near, tech.space(layer), same_net=False
        )
        if why and why != PLATE_SPACE:
            return (), FILL_ROOM
        plate |= why == PLATE_SPACE
        if _poly_blocked(room, fill, near):
            return (), FILL_COMP
        if _over_gate(fill, near):
            return (), FILL_GATE
    if plate:
        return (), FILL_PLATE_SPACE
    return tuple(fills), ""


def _on_pin(room: Room, shapes: Iterable[Shape]) -> bool:
    """Whether one of `shapes` overlaps a pin of its net on its layer."""
    return any(
        pin.net == shape.net
        and pin.layer == shape.layer
        and pin.rect.overlaps(shape.rect)
        for shape in shapes
        for pin in room.pins
    )


def _pad_blocker(room: Room, pad: Shape, near: _Near) -> str:
    """What stops `pad` among the shapes `near` it, "" if nothing does,
    but the notches that it leaves beside more of its net, which a fill
    closes (`_notch_fill`), and a MIM plate's space (`_near_plate`), which
    its callers judge after the rest."""
    tech = room.tech
    same = [
        shape
        for shape in near.near((pad.layer,), pad.rect, tech.space(pad.layer))
        if shape.net == pad.net
    ]
    if covered(pad.rect, [shape.rect for shape in same]):
        return COVERED
    if not room.box.contains(pad.rect):
        return "cell boundary"
    if any(_narrow_corner(pad.rect, other.rect) for other in same):
        return "same-net corner neck"
    # A MIM plate's space is judged last, with the pad's fill (`end_pads`),
    # so that what else stops the pad keeps its words.
    why = _blocker(room, pad, (pad.rect,), near, tech.space(pad.layer), same_net=False)
    if why and why != PLATE_SPACE:
        return "metal or cut spacing, or abutment"
    # A poly pad keeps the PDK's poly-to-diffusion space from diffusion
    # and taps alike, and never covers either, which would make a gate.
    if _poly_blocked(room, pad, near):
        return POLY_TO_COMP
    return ""


@dataclass
class _Proposal:
    """One pad, or a group of mirrored pads, with room among what is drawn
    so far, which a reading draws unless it stands too near another's:
    each member's cut, line, pad and why it isn't drawn ("" or COVERED),
    the fill that closes its notches, the mirrors that map the group, each
    an axis and its centre, and the cluster of proposals that its fill
    joins it to, by the number of one of them, which `_contested_pads`
    sets; and its members, by their place in `members`, that go without
    by a partner's statement alone, where a statement keeps their
    cluster's fill out (`PARTNER_FILL_STATED`), which it sets too."""

    members: list[tuple[Shape, Shape, Shape, str]]
    fills: tuple[Shape, ...]
    axes: tuple[tuple[str, int], ...] = ()
    cluster: int = -1
    partnered: frozenset[int] = frozenset()

    def drawn(self) -> list[Shape]:
        return [p for _, _, p, why in self.members if not why]


def _symmetric(fills: Collection[Shape], axes: Iterable[tuple[str, int]]) -> bool:
    """Whether `fills` are their own mirror image about each of the axes."""
    rects = {(fill.layer, fill.rect) for fill in fills}
    return all(
        (layer, _mirror(rect, axis, center)) in rects
        for axis, center in axes
        for layer, rect in rects
    )


def _signature(pad: Shape, fills: Sequence[Shape]) -> tuple[object, ...]:
    """A pad's fill as it stands about the pad, the same for every pad
    filled alike, whether moved or mirrored."""
    cx, cy = pad.rect.x0 + pad.rect.x1, pad.rect.y0 + pad.rect.y1
    views = []
    for sx, sy in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
        views.append(
            tuple(
                sorted(
                    tuple(
                        sorted(
                            (sx * (2 * x - cx), sy * (2 * y - cy))
                            for x in (f.rect.x0, f.rect.x1)
                            for y in (f.rect.y0, f.rect.y1)
                        )
                    )
                    for f in fills
                )
            )
        )
    return pad.layer, pad.rect.width, pad.rect.height, min(views)


def covers(
    statement: NoEndPads | NoNotchFill | LeastEnclosures,
    line: Shape,
    cut: Shape | None,
    cut_vias: Mapping[tuple[str, Rect], str] | None,
) -> bool:
    """Whether `statement` covers the end of `line` at `cut`: by the line's
    net and layer, and, where it names vias (`NoEndPads.at`), by the via
    that drew the cut, which `cut_vias` gives by the cut's layer and
    rectangle (decisions/routing.md, "The lowering keeps the room
    of the end pad ..."); never at a cut that another drawing drew, a
    subcell's that the cell places, by the scope that the cut carries
    (`Shape.scope`), whose own statements answer for its cuts
    (layout/subcells.py), nor for a line that the cell doesn't draw, a
    placed block's end at its cut, by the scope that the line carries
    (`Layout._relax`): a cell explains only a landing that it draws."""
    if (cut is not None and cut.scope) or line.scope:
        return False
    at = statement.at if isinstance(statement, NoEndPads) else ()
    return (
        (not statement.nets or line.net in statement.nets)
        and (not statement.layers or line.layer in statement.layers)
        and (
            not at
            or (cut is not None and (cut_vias or {}).get((cut.layer, cut.rect)) in at)
        )
    )


def end_pads(
    tech: Tech,
    cuts: Sequence[Shape],
    obstacles: Sequence[Shape],
    room: Room,
    *,
    net_images: Mapping[str, str] | None = None,
    matched_groups: Sequence[Sequence[Collection[str]]] = (),
    no_end_pads: Sequence[NoEndPads | LeastEnclosures] = (),
    no_notch_fill: Sequence[NoNotchFill] = (),
    candidates: Callable[
        [Tech, Shape, Sequence[Shape]], list[tuple[Shape, Shape]]
    ] = end_pad_candidates_at_cut,
    stated_why: str = STATED_PADS,
    keep_pins: bool = False,
    match_pads: bool = False,
    cut_vias: Mapping[tuple[str, Rect], str] | None = None,
) -> list[EndPad]:
    """The end pads that `cuts` take among `obstacles`, at the ends of
    narrow lines (`end_pad_candidates_at_cut`), or the pads of another
    reading of the cuts' landings that `candidates` gives, as the relaxed
    enclosures' (`enclosure_candidates_at_cut`), with the same-net fill
    that closes the notches that they would leave (`_notch_fill`), and why
    those not drawn aren't: the latest outcome of each cut's end on a
    conductor, along or across x, in a canonical order. A pad can make a
    neighbouring cut the new end of a narrow line, or change the line that
    it reads, so the cuts are read again, up to four times, until no pad
    is added; an end whose line hasn't changed isn't judged again. A pad
    judged in one reading is judged among what that reading has drawn so
    far, which may hold a pad that a later reading withdraws, as its end's
    new line takes none: so at the end each pad, with its fill, that the
    drawing leaves in a notch, a gap or a corner meeting of its net's
    metal that `Layout.finish` refuses goes without too, with the pads
    tied to it (`_withdrawn_notches`); and the outcome of an end left
    without a pad stands only where the finished drawing still reads the
    end there (`_still_ends`), as a pad drawn after it was judged may
    cover it, so that every outcome is of an end of the finished cell. In
    each
    reading, every pad, or pair of mirrored pads, is judged against what
    is drawn so far, and those that stand clear of each other are drawn;
    pads of one net that would leave a notch between them are filled
    together, and two that stand too near otherwise both go without
    (`_contested_pads`), so that neither the order of the cuts nor a
    mirror of the cell changes what is drawn. Mirrored pads are taken by
    the groups that mirroring joins (`_mirror_groups`), a pair, or four at
    the corners of a rectangle, all where all have room, else none, and
    with a fill only where the fill is its own image under each of the
    group's mirrors; a group that isn't closed under its mirrors, as three
    of those four, goes without (`AMBIGUOUS_IMAGE`). A cut on a net that
    has another as its mirror image (`net_images`) takes its pad only with
    its mirror images' pads; one without a mirrored pad takes none. The pads
    of a matched group's nets (`matched_groups`, each by member) take a
    fill only where every member's pads take one alike, and where
    `match_pads`, as for the relaxed enclosures, any pad only so
    (`_match_fills`). A cut whose line a `no_end_pads`
    statement covers, or a `least_enclosures` one for the relaxed
    enclosures (`stated_why`), by its net and conductor, takes none, and
    nor does its mirror image, of a `no_end_pads` that names vias (`at`)
    only a cut that one of them drew, by `cut_vias`, each routing via's
    cuts by their layer and rectangle, as the lowering named them
    (`Cell.named_cuts`); one that a `no_notch_fill` statement covers
    takes no pad that needs a fill. No statement covers a cut that a
    subcell that the cell places drew, by its scope (`Shape.scope`), which
    its own statements answer for (`covers`). Where `keep_pins`, as for the relaxed
    enclosures, no pad or fill overlaps a pin of its net on its layer
    (`ON_PIN`): what a parent lands on stays as drawn, as a child's
    layout never depends on its parent."""
    images = net_images or {}
    obstacles = _in_order(obstacles)
    near = _Near(obstacles)
    joined = _Joined(tech, obstacles)
    by_net: dict[str, list[Shape]] = defaultdict(list)
    for shape in obstacles:
        by_net[shape.net].append(shape)
    ordered = sorted(cuts, key=_shape_key)
    # Each cut's end on a conductor, along or across x, and its latest
    # outcome: a pad drawn at a neighbouring cut can change the line that
    # it reads, which is judged again, but an end whose line hasn't
    # changed keeps its outcome.
    decided: dict[tuple[Shape, str, bool], EndPad] = {}

    def key(cut: Shape, line: Shape) -> tuple[Shape, str, bool]:
        return cut, line.layer, line.rect.height > line.rect.width

    def stated(
        line: Shape,
        statements: Sequence[NoEndPads | NoNotchFill | LeastEnclosures],
        cut: Shape | None = None,
    ) -> bool:
        return any(covers(s, line, cut, cut_vias) for s in statements)

    for _ in range(4):
        found = [
            (cut, line, pad)
            for cut in ordered
            for line, pad in candidates(tech, cut, by_net[cut.net])
            if key(cut, line) not in decided or decided[key(cut, line)].line != line
        ]
        # The groups of one or two pads that fit among what is drawn so
        # far, which this reading draws unless they stand too near another.
        proposals: list[_Proposal] = []

        def mirrored(number: int) -> Iterable[tuple[tuple[str, int], Hashable]]:
            cut, line, pad = found[number]
            for axis, center in _stated_axes(room.box, images):
                yield (
                    (axis, center),
                    (
                        images.get(cut.net, cut.net),
                        cut.layer,
                        line.layer,
                        _mirror(cut.rect, axis, center),
                        _mirror(pad.rect, axis, center),
                    ),
                )

        keys = [
            (cut.net, cut.layer, line.layer, cut.rect, pad.rect)
            for cut, line, pad in found
        ]
        for mirror_group in _mirror_groups(keys, mirrored):
            group = [found[number] for number in mirror_group.numbers]
            cut, line, _ = group[0]
            if not mirror_group.closed:
                for c, l, _ in group:
                    decided[key(c, l)] = EndPad(c, l, None, AMBIGUOUS_IMAGE)
                continue
            if len(group) == 1 and images.get(cut.net, cut.net) != cut.net:
                decided[key(cut, line)] = EndPad(cut, line, None, NO_IMAGE_PAD)
                continue
            covered = [stated(l, no_end_pads, c) for c, l, _ in group]
            if any(covered):
                # A member that a statement covers is its; a foreign one, a
                # subcell's, that only its mirror image's statement keeps
                # unpadded is kept by the mirror alone (`IMAGE_STATED`).
                for (c, l, _), own in zip(group, covered, strict=True):
                    blocked = own or not (c.scope or l.scope)
                    decided[key(c, l)] = EndPad(
                        c, l, None, stated_why if blocked else IMAGE_STATED
                    )
                continue
            # A pad that the metal there already covers needs no drawing,
            # and leaves its mirror image's to its own room.
            whys = [_pad_blocker(room, p, near) for _, _, p in group]
            if not any(why not in ("", COVERED) for why in whys):
                # The group's pads keep their room from each other too.
                for i, (_, _, p) in enumerate(group):
                    for j, (_, _, other) in enumerate(group):
                        if i == j or whys[i]:
                            continue
                        if p.net == other.net and _narrow_corner(p.rect, other.rect):
                            whys[i] = "same-net corner neck"
                        elif _blocker(
                            room,
                            p,
                            (p.rect,),
                            _Near((other,)),
                            tech.space(p.layer),
                            same_net=False,
                        ) not in ("", PLATE_SPACE):
                            whys[i] = "metal or cut spacing, or abutment"
            if any(why not in ("", COVERED) for why in whys):
                for (c, l, _), why in zip(group, whys, strict=True):
                    decided[key(c, l)] = EndPad(c, l, None, why or IMAGE_PAD_BLOCKED)
                continue
            proposal = _Proposal(
                [(c, l, p, why) for (c, l, p), why in zip(group, whys, strict=True)],
                (),
                mirror_group.axes,
            )
            fills, why = _notch_fill(room, proposal.drawn(), near, joined)
            why = f"{NOTCH}{why}" if why else ""
            if not why and keep_pins and _on_pin(room, (*proposal.drawn(), *fills)):
                why = ON_PIN
            if not why and fills:
                kept = [stated(l, no_notch_fill, c) for c, l, _ in group]
                if any(kept):
                    # A member that the statement covers is its; a foreign
                    # one that only its image's statement keeps unfilled is
                    # kept by its partner (`PARTNER_FILL_STATED`).
                    for (c, l, _), own in zip(group, kept, strict=True):
                        held = own or not (c.scope or l.scope)
                        decided[key(c, l)] = EndPad(
                            c, l, None, STATED_FILL if held else PARTNER_FILL_STATED
                        )
                    continue
                if not _symmetric(fills, proposal.axes):
                    why = IMAGE_FILL
            if not why and any(
                _near_plate(room, p.layer, (p.rect,), near) for p in proposal.drawn()
            ):
                why = PLATE_SPACE
            if why:
                for c, l, _ in group:
                    decided[key(c, l)] = EndPad(c, l, None, why)
                continue
            proposal.fills = fills
            proposals.append(proposal)
        contested = _contested_pads(
            room,
            proposals,
            near,
            joined,
            lambda line, cut: stated(line, no_notch_fill, cut),
        )
        if keep_pins:
            # A cluster's fill too keeps off its net's pins.
            for number, proposal in enumerate(proposals):
                if number not in contested and _on_pin(room, proposal.fills):
                    contested[number] = ON_PIN
        _match_fills(proposals, contested, matched_groups, bare=match_pads)
        added = False
        # A cluster's fill is on each of its proposals, and drawn once.
        filled: set[Shape] = set()
        for number, proposal in enumerate(proposals):
            drawn = number not in contested
            for i, (c, l, p, why) in enumerate(proposal.members):
                if not drawn:
                    left = contested[number]
                    if left == STATED_FILL and i in proposal.partnered:
                        left = PARTNER_FILL_STATED
                    decided[key(c, l)] = EndPad(c, l, None, left)
                elif why:
                    decided[key(c, l)] = EndPad(c, l, None, why)
                else:
                    decided[key(c, l)] = EndPad(c, l, p, fills=proposal.fills)
            if drawn:
                fresh = [fill for fill in proposal.fills if fill not in filled]
                filled.update(fresh)
                for shape in (*proposal.drawn(), *fresh):
                    near.add(shape)
                    joined.add(shape)
                    by_net[shape.net].append(shape)
                    added = True
        if not added:
            break
    outcomes = _withdrawn_notches(
        tech,
        room,
        [
            decided[k]
            for k in sorted(decided, key=lambda k: (_shape_key(k[0]), k[1], k[2]))
        ],
        obstacles,
        images,
        matched_groups,
    )
    return _still_ends(tech, outcomes, obstacles, candidates)


def _still_ends(
    tech: Tech,
    outcomes: Sequence[EndPad],
    obstacles: Sequence[Shape],
    candidates: Callable[[Tech, Shape, Sequence[Shape]], list[tuple[Shape, Shape]]],
) -> list[EndPad]:
    """`outcomes` without each that left its end without a pad, but for one
    already covered, whose end the finished drawing, `obstacles` and the
    outcomes' pads and fills, no longer reads at its cut, on its conductor
    along or across x, by `candidates`, the reading that judged it. A
    reading judges an end among what is drawn so far, and a later one reads
    again only the ends that it finds: a pad drawn after the end was judged
    may cover it, or make its line no narrow line's end, as the pad of a
    via2 does a via3's end on m3 at the same place, and the end's outcome
    would stand for an end that the finished cell doesn't have, which the
    deck doesn't read either. An end that the finished drawing still reads
    keeps its outcome, its latest, though a pad that `_withdrawn_notches`
    took out may have changed its line since."""
    by_net: dict[str, list[Shape]] = defaultdict(list)
    for shape in obstacles:
        by_net[shape.net].append(shape)
    drawn: set[Shape] = set()
    for outcome in outcomes:
        pads = () if outcome.pad is None else (outcome.pad,)
        for shape in (*pads, *outcome.fills):
            if shape not in drawn:
                drawn.add(shape)
                by_net[shape.net].append(shape)
    ends: dict[Shape, set[tuple[str, bool]]] = {}
    kept: list[EndPad] = []
    for outcome in outcomes:
        if outcome.pad is None and outcome.why != COVERED:
            cut = outcome.cut
            if cut not in ends:
                ends[cut] = {
                    (line.layer, line.rect.height > line.rect.width)
                    for line, _ in candidates(tech, cut, by_net[cut.net])
                }
            line = outcome.line
            if (line.layer, line.rect.height > line.rect.width) not in ends[cut]:
                continue
        kept.append(outcome)
    return kept


def _withdrawn_notches(
    tech: Tech,
    room: Room,
    outcomes: Sequence[EndPad],
    obstacles: Sequence[Shape],
    images: Mapping[str, str],
    matched_groups: Sequence[Sequence[Collection[str]]],
) -> list[EndPad]:
    """`outcomes` without each pad, its fills with it, that the finished
    drawing, `obstacles` and the outcomes' pads and fills, leaves in a
    notch, a gap or a corner meeting of its net's metal that
    `Layout.finish` refuses (`connectivity.notch_sites`, the rule that
    `connectivity.notches` reads): one of the two shapes that face each
    other across the gap, or a shape on whose outline one of the two
    corners stands. With each such pad go the pads that pair with it,
    each pad that mirroring ties to one (`_stated_axes`) and each of its
    matched group's nets' pads on its layer, as their pads and fills go
    alike or not at all, and theirs in turn (`_tied_pads`); again until no
    pad does. The rounds judge each pad among what is drawn so far, which
    may hold a pad that a later reading withdraws, its end's new line
    taking none: a pad judged beside it found the gap to more of its net
    covered and took no fill, and without it faces that metal across a
    notch, or meets it at a corner, that nothing fills. A pad that this
    withdraws goes without (`UNCOVERED_NOTCH`). Where no notch is left, the
    pads and fills that, on the finished geometry, stand within a MIM
    capacitor's space of its bottom plate as its decks grow it, or grow it
    within the space of other metal (`_plate_breaks`), go without so too,
    with the pads tied to them (`PLATE_SPACE`), again until none does."""
    result = list(outcomes)
    axes = _stated_axes(room.box, images)
    # Each round withdraws a pad, or ends.
    for _ in range(len(result) + 1):
        owners: dict[Shape, list[int]] = defaultdict(list)
        for i, outcome in enumerate(result):
            if outcome.pad is not None:
                for shape in (outcome.pad, *outcome.fills):
                    owners[shape].append(i)
        on_net: dict[tuple[str, str], list[Shape]] = defaultdict(list)
        for shape in owners:
            on_net[(shape.layer, shape.net)].append(shape)
        layers = {layer for layer, _ in on_net}
        drawing = [*(s for s in obstacles if s.layer in layers), *owners]
        notched: set[int] = set()
        for site in connectivity.notch_sites(drawing, tech, among=on_net):
            for shape in site.shapes:
                notched.update(owners.get(shape, ()))
            for x, y in site.points:
                for shape in on_net[(site.layer, site.net)]:
                    r = shape.rect
                    if r.x0 <= x <= r.x1 and r.y0 <= y <= r.y1:
                        notched.update(owners[shape])
        why = UNCOVERED_NOTCH
        if not notched:
            shapes = list(owners)
            notched = {
                i for k in _plate_breaks(room, shapes) for i in owners[shapes[k]]
            }
            why = PLATE_SPACE
        if not notched:
            break
        for i in _tied_pads(result, notched, axes, images, matched_groups):
            result[i] = EndPad(result[i].cut, result[i].line, None, why)
    return result


def _tied_pads(
    outcomes: Sequence[EndPad],
    seeds: Collection[int],
    axes: Sequence[tuple[str, int]],
    images: Mapping[str, str],
    matched_groups: Sequence[Sequence[Collection[str]]],
) -> set[int]:
    """The outcomes, by number, whose pads go with those of `seeds`: the
    closure of `seeds` under the ties between drawn pads, a pad's mirror
    image about each of `axes`, its net's image's cut there (`images`),
    and the pads on its line's layer of each net of a matched group of its
    net's (`matched_groups`), so that withdrawing them leaves every mirror
    pair and matched group padded alike."""
    padded = [i for i, outcome in enumerate(outcomes) if outcome.pad is not None]
    at: dict[tuple[str, str, Rect], list[int]] = defaultdict(list)
    on_layer: dict[tuple[str, str], list[int]] = defaultdict(list)
    for i in padded:
        cut = outcomes[i].cut
        at[(cut.net, cut.layer, cut.rect)].append(i)
        on_layer[(cut.net, outcomes[i].line.layer)].append(i)
    tied = set(seeds)
    todo = sorted(tied)
    while todo:
        i = todo.pop()
        cut, layer = outcomes[i].cut, outcomes[i].line.layer
        found = [
            j
            for a, c in axes
            for j in at.get(
                (images.get(cut.net, cut.net), cut.layer, _mirror(cut.rect, a, c)), ()
            )
        ]
        for group in matched_groups:
            if any(cut.net in nets for nets in group):
                found += [
                    j for nets in group for net in nets for j in on_layer[(net, layer)]
                ]
        for j in found:
            if j not in tied:
                tied.add(j)
                todo.append(j)
    return tied


def _contested_pads(
    room: Room,
    proposals: Sequence[_Proposal],
    near: _Near,
    joined: _Joined,
    fill_stated: Callable[[Shape, Shape], bool],
) -> dict[int, str]:
    """The proposals, by number, that go without, each with why; and the
    fill of each of the rest, which this sets (`_Proposal.fills`). Two
    proposals of one net whose pads or fills would leave a notch between
    them are filled together (`_notch_fill`), and both go without where no
    fill closes it. The rest that a notch joins so are filled together,
    each cluster at once, so that one fill closes what two would, and go
    without together where no fill closes theirs, a statement keeps it
    unfilled, or a mirrored pair of them isn't filled alike; of a cluster
    that a statement keeps unfilled, a member of a subcell's cut, by the
    scope that the cut carries (`Shape.scope`), which no statement of the
    cell's covers, goes without by its
    partner's (`PARTNER_FILL_STATED`, `_Proposal.partnered`), member by
    member. Then, of every
    two shapes of different clusters that stand too near, of another net
    nearer than its space, or of the same net leaving a notch or a narrow
    corner, or of whatever net within a MIM plate's space of the plate as
    the other grows it, as two pads that each keep it alone may not
    together (`_near_plate`), both clusters go without (`CONTESTED_PAD`)."""
    tech = room.tech
    contested: dict[int, str] = {}

    def notched(a: Shape, b: Shape, drawn: _Near | None = None) -> bool:
        if a.net != b.net:
            return False
        covering = [
            s.rect
            for index in (near, drawn)
            if index is not None
            for s in _same_near(room, (a, b), index)
        ]
        return _notched(room, a, b, [*covering, a.rect, b.rect])

    def pairs(
        groups: Sequence[Sequence[Shape]],
    ) -> Iterable[tuple[int, int, Shape, Shape]]:
        """Each two shapes of different groups that may stand within a
        space of each other, once, with their groups' numbers."""
        index = _Near()
        owners: list[int] = []
        for number, group in enumerate(groups):
            for shape in group:
                index.add(shape)
                owners.append(number)
        for i, shape in enumerate(index.shapes):
            reach = _reach(room, shape.layer, tech.space(shape.layer))
            for j in index.indices((shape.layer,), shape.rect, reach):
                if j > i and owners[j] != owners[i]:
                    yield owners[i], owners[j], shape, index.shapes[j]

    # The proposals that a notch would join, each two filled together, or
    # both left without where no fill closes it.
    linked: set[tuple[int, int]] = set()
    for one, other, a, b in pairs([[*p.drawn(), *p.fills] for p in proposals]):
        if notched(a, b):
            linked.add((min(one, other), max(one, other)))
    for one, other in sorted(linked):
        pads = [*proposals[one].drawn(), *proposals[other].drawn()]
        _, why = _notch_fill(room, pads, near, joined)
        if why:
            for number in (one, other):
                contested.setdefault(number, f"{NOTCH}{WITH_PAD}{why}")
    # The rest that notches join, in clusters, each filled at once.
    parent = list(range(len(proposals)))

    def root(number: int) -> int:
        while parent[number] != number:
            number = parent[number]
        return number

    for one, other in sorted(linked):
        if one not in contested and other not in contested:
            low, high = sorted((root(one), root(other)))
            parent[high] = low
    clusters: dict[int, list[int]] = defaultdict(list)
    for number in range(len(proposals)):
        if number not in contested:
            clusters[root(number)].append(number)
            proposals[number].cluster = root(number)
    for members in clusters.values():
        if len(members) == 1:
            continue
        pads = [pad for number in members for pad in proposals[number].drawn()]
        fills, why = _notch_fill(room, pads, near, joined)
        why = f"{NOTCH}{WITH_PAD}{why}" if why else ""
        kept = {
            number
            for number in members
            if any(
                fill_stated(line, cut) for cut, line, _, _ in proposals[number].members
            )
        }
        if not why and fills and kept:
            # Each member of the cluster goes without by the statement; one
            # of a subcell's cut (`Shape.scope`), which no statement of the
            # cell's covers, by its partner's, member by member, as a
            # mirrored proposal may hold the cell's cut and a subcell's.
            for number in members:
                contested[number] = STATED_FILL
                proposals[number].partnered = frozenset(
                    i
                    for i, (cut, line, _, _) in enumerate(proposals[number].members)
                    if (cut.scope or line.scope) and not fill_stated(line, cut)
                )
            continue
        if not why and fills:
            if any(not _symmetric(fills, proposals[number].axes) for number in members):
                why = IMAGE_FILL
        for number in members:
            if why:
                contested[number] = why
            else:
                proposals[number].fills = fills
    # What is left to draw keeps its room, cluster from cluster.
    owners = [m for m in clusters.values() if not set(m) & contested.keys()]
    groups = [
        [
            *(pad for number in members for pad in proposals[number].drawn()),
            *proposals[members[0]].fills,
        ]
        for members in owners
    ]
    together = _Near(shape for group in groups for shape in group)
    for one, other, a, b in pairs(groups):
        if a.net != b.net:
            clash = _blocker(
                room, a, (a.rect,), _Near((b,)), tech.space(a.layer), same_net=False
            ) not in ("", PLATE_SPACE)
        else:
            clash = _narrow_corner(a.rect, b.rect) or notched(a, b, together)
        # Each keeps the plate's space alone; together, the one may grow the
        # plate within the other's.
        clash = clash or _near_plate(room, a.layer, (a.rect,), _Near((b,)))
        if clash:
            for number in (*owners[one], *owners[other]):
                contested.setdefault(number, CONTESTED_PAD)
    return contested


def _match_fills(
    proposals: Sequence[_Proposal],
    contested: dict[int, str],
    matched_groups: Sequence[Sequence[Collection[str]]],
    *,
    bare: bool = False,
) -> None:
    """Withhold, in `contested`, the filled proposals on a matched group's
    nets, and where `bare` the unfilled ones too, unless the pads of every
    member with nets of its own (`nets`, by member) take them alike: the
    same pads and fills about them, moved or mirrored, as many of each
    (`_signature`), and with each the proposals that its fill joins it
    to. A member whose nets are all shared has none
    of its own to fill otherwise. Every group is judged against what the
    last round left drawn, and what they withhold is withheld together,
    until no group withholds more, so that the order of the groups
    changes nothing: a proposal that one group withholds can leave
    another group, which took it as alike, unequal."""
    while True:
        withheld: set[int] = set()
        for group in matched_groups:
            filled: list[int] = []
            views: list[Counter[tuple[object, ...]]] = []
            for nets in group:
                if not nets:
                    continue
                view: Counter[tuple[object, ...]] = Counter()
                for number, proposal in enumerate(proposals):
                    if (not proposal.fills and not bare) or number in contested:
                        continue
                    for pad in proposal.drawn():
                        if pad.net in nets:
                            view[_signature(pad, proposal.fills)] += 1
                            filled.append(number)
                views.append(view)
            if any(view != views[0] for view in views[1:]):
                withheld.update(filled)
        clusters = {proposals[number].cluster for number in withheld}
        withheld.update(
            number
            for number, proposal in enumerate(proposals)
            if proposal.cluster in clusters and number not in contested
        )
        if not withheld:
            return
        for number in sorted(withheld):
            contested.setdefault(
                number, MATCHED_FILL if proposals[number].fills else MATCHED_PAD
            )


def _cover_past(cut: Rect, rects: Sequence[Rect], side: str) -> int:
    """How far `rects` cover the strip beyond `cut`'s `side`, along the
    whole side: the furthest of their edges beyond it to which the strip
    is covered, as coverage only shrinks as the strip widens."""
    if side == "left":
        ends = {cut.x0 - r.x0 for r in rects}
    elif side == "right":
        ends = {r.x1 - cut.x1 for r in rects}
    elif side == "bottom":
        ends = {cut.y0 - r.y0 for r in rects}
    else:
        ends = {r.y1 - cut.y1 for r in rects}
    reach = 0
    for d in sorted(e for e in ends if e > 0):
        if not covered(_strip(cut, side, d), rects):
            break
        reach = d
    return reach


def enclosure_candidates_at_cut(
    tech: Tech, cut: Shape, shapes: Sequence[Shape]
) -> list[tuple[Shape, Shape]]:
    """The landings of `cut` on the metals that enclose it whose
    enclosure falls short of the relaxed figure (`Tech.relaxed_enclosure`)
    on a side, or at both of each pair of opposite sides, the ends, each
    with the pad that relaxes it there: the cut grown by the relaxed
    ends' figure on the pair that needs the less, left and right where
    they tie, and by the sides' elsewhere, and spanning what the landing
    covers within the ends' figure of the cut. A landing reads as the metal of
    the cut's net about it, how far it covers past each side."""
    result: list[tuple[Shape, Shape]] = []
    c = cut.rect
    for layer in tech.connects(cut.layer):
        relaxed = tech.relaxed_enclosure(layer, cut.layer)
        if relaxed is None:
            continue
        reach = relaxed.ends + tech.space(layer)
        rects = [
            s.rect
            for s in shapes
            if s.layer == layer and s.net == cut.net and s.rect.overlaps(c.grown(reach))
        ]
        if not covered(c, rects):
            continue
        past = {side: _cover_past(c, rects, side) for side in _SIDES}
        across = max(0, relaxed.ends - past["left"]) + max(
            0, relaxed.ends - past["right"]
        )
        along = max(0, relaxed.ends - past["bottom"]) + max(
            0, relaxed.ends - past["top"]
        )
        ends = ("left", "right") if across <= along else ("bottom", "top")
        figure = {
            side: relaxed.ends if side in ends else relaxed.sides for side in _SIDES
        }
        if all(past[side] >= figure[side] for side in _SIDES):
            continue
        landing = Rect(
            c.x0 - past["left"],
            c.y0 - past["bottom"],
            c.x1 + past["right"],
            c.y1 + past["top"],
        )
        # As wide as the landing within the ends' figure of the cut, so
        # that it leaves no stub narrower than the metal that it grows,
        # but copies no more of a wide landing than that.
        bound = c.grown(relaxed.ends)
        pad = Rect(
            min(c.x0 - figure["left"], max(landing.x0, bound.x0)),
            min(c.y0 - figure["bottom"], max(landing.y0, bound.y0)),
            max(c.x1 + figure["right"], min(landing.x1, bound.x1)),
            max(c.y1 + figure["top"], min(landing.y1, bound.y1)),
        )
        least = tech.width(layer)
        if pad.width < least:
            pad = Rect.centered(pad.cx, pad.cy, least, pad.height)
        if pad.height < least:
            pad = Rect.centered(pad.cx, pad.cy, pad.width, least)
        # Outward onto the grid, as a cut may stand off it.
        pad = Rect(
            tech.snap_down(pad.x0),
            tech.snap_down(pad.y0),
            tech.snap_up(pad.x1),
            tech.snap_up(pad.y1),
        )
        result.append((Shape(layer, landing, cut.net), Shape(layer, pad, cut.net)))
    return result


_SIDES = ("left", "right", "bottom", "top")


def enclosure_findings(
    tech: Tech,
    cuts: Sequence[Shape],
    finished: Sequence[Shape],
    room: Room,
    outcomes: Sequence[EndPad],
    statements: Sequence[LeastEnclosures],
    candidates: Callable[
        [Tech, Shape, Sequence[Shape]], list[tuple[Shape, Shape]]
    ] = enclosure_candidates_at_cut,
) -> list[G13Line]:
    """G13's check of the finished cell's relaxed enclosures, apart from
    the pass: each of `cuts`' landings whose enclosure falls short of the
    relaxed figure, with room for the pad that relaxes it alone
    (`enclosure_candidates_at_cut`, `_pad_blocker`, `_notch_fill`), with
    what explains it: a `least_enclosures` statement, or why the pass
    (`outcomes`) left it; a finding that neither explains is a pad that
    the pass left out without saying why. Each finding is the cut on the
    metal's layer, with the relaxed ends' figure and the enclosure that
    its nearer ends reach. No statement explains a cut that a subcell
    that the cell places drew, by its scope (`covers`). The landings are
    those that `candidates` reads, by default all of the cut's
    (`enclosure_candidates_at_cut`); a cell reads those of its own drawing
    alone at a cut that another drawing drew (`Layout._relax`)."""
    finished = _in_order(finished)
    near = _Near(finished)
    joined = _Joined(tech, finished)
    by_net: dict[str, list[Shape]] = defaultdict(list)
    for shape in finished:
        by_net[shape.net].append(shape)
    why = {(o.cut, o.line.layer): o.why for o in outcomes if o.why}
    result: list[G13Line] = []
    for cut in sorted(cuts, key=_shape_key):
        for line, pad in candidates(tech, cut, by_net[cut.net]):
            if _pad_blocker(room, pad, near) or _near_plate(
                room, pad.layer, (pad.rect,), near
            ):
                continue
            if _notch_fill(room, (pad,), near, joined)[1] or _on_pin(room, (pad,)):
                continue
            relaxed = tech.relaxed_enclosure(line.layer, cut.layer)
            assert relaxed is not None
            c, r = cut.rect, line.rect
            drawn = max(min(c.x0 - r.x0, r.x1 - c.x1), min(c.y0 - r.y0, r.y1 - c.y1))
            target = Shape(line.layer, cut.rect, cut.net)
            stated = next(
                (
                    s.why
                    for s in statements
                    if (not s.nets or cut.net in s.nets)
                    and (not s.layers or line.layer in s.layers)
                    and not cut.scope
                    and not line.scope
                ),
                "",
            )
            if stated:
                result.append(
                    G13Line(
                        target,
                        relaxed.ends,
                        drawn,
                        STATED_ENCLOSURES,
                        stated,
                        "enclosure",
                    )
                )
            elif (cut, line.layer) in why:
                result.append(
                    G13Line(
                        target,
                        relaxed.ends,
                        drawn,
                        OUTCOME,
                        why[(cut, line.layer)],
                        "enclosure",
                    )
                )
            else:
                result.append(G13Line(target, relaxed.ends, drawn, kind="enclosure"))
    return result


def space_findings(
    tech: Tech,
    placed: Sequence[tuple[str, Shape]],
    room: Room,
) -> list[G13Line]:
    """G13's check of the finished cell's spaces: each pair of different
    nets' metal on a layer that stands nearer than Ledare's relaxed space
    (`Tech.relaxed_space`) though no nearer than the least, measured as DRC
    measures a space, of `placed`, the cell's shapes and its children's
    flattened, each with the path of instances it is in ("" for the cell's
    own): the cell's own pairs, its own against a child's, and two
    children's, but not two shapes of one child, which that child's check
    found. With what explains it: the `least_spaces` statement that covers
    it; a finding that none explains is a pair that a drawer placed at the
    least without saying why. Each finding is the pair's shape of the cell's own, or
    either child's where neither is, with the relaxed space and the space
    that it stands at."""
    placed = sorted(
        placed,
        key=lambda p: (*_shape_key(p[1]), p[1].relaxed_strip, p[1].source, p[0]),
    )
    near = _Near(s for _, s in placed if s.layer in tech.metals and s.net)
    child = {
        id(shape): path.split("/")[0]
        for path, shape in placed
        if shape.layer in tech.metals
    }
    result: list[G13Line] = []
    seen: set[tuple[int, int]] = set()

    # The cell's own shapes first, so that a finding is the cell's own
    # shape where the pair has one.
    for a in sorted(near.shapes, key=lambda s: (child[id(s)] != "", _shape_key(s))):
        relaxed = tech.relaxed_space(a.layer)
        if relaxed is None:
            continue
        least = tech.space(a.layer)
        for b in near.near((a.layer,), a.rect, relaxed):
            if b.net == a.net or child[id(a)] and child[id(a)] == child[id(b)]:
                continue
            key = (min(id(a), id(b)), max(id(a), id(b)))
            if key in seen:
                continue
            dx, dy = _offsets(a.rect, b.rect)
            if (dx, dy) == (0, 0) or _closer(a.rect, b.rect, least):
                continue
            if not _closer(a.rect, b.rect, relaxed):
                continue
            seen.add(key)
            apart = math.isqrt(dx * dx + dy * dy)
            stated = next(
                (s.why for s in room.least_spaces if s.covers(a.net, b.net, a.layer)),
                "",
            )
            if stated:
                result.append(
                    G13Line(a, relaxed, apart, STATED_SPACES, stated, "space")
                )
            else:
                result.append(G13Line(a, relaxed, apart, kind="space"))
    return result


@dataclass(frozen=True)
class EndCap:
    """One gate's end cap, at a finger's free end ("low" or "high" along
    the gate), lengthened by `strip`, or why it isn't."""

    gate: Shape
    end: str
    strip: Shape | None
    why: str = ""


def _crossing(gate: Rect, diffusion: Sequence[Rect]) -> tuple[bool, int, int] | None:
    """How `gate`'s poly crosses `diffusion`, by the channel rather than
    by the poly's shape, as a long channel's poly is wider than tall:
    whether it runs along y, and the span of the diffusion along it, where
    the diffusion spans the poly across and the poly reaches its ends, one
    span; None where it doesn't cross so."""
    for vertical in (True, False):
        spans = sorted(
            (d.y0, d.y1) if vertical else (d.x0, d.x1)
            for d in diffusion
            if d.overlaps(gate)
            and (
                d.x0 <= gate.x0 and gate.x1 <= d.x1
                if vertical
                else d.y0 <= gate.y0 and gate.y1 <= d.y1
            )
        )
        merged: list[tuple[int, int]] = []
        for low, high in spans:
            if merged and low <= merged[-1][1]:
                merged[-1] = (merged[-1][0], max(high, merged[-1][1]))
            else:
                merged.append((low, high))
        start, stop = (gate.y0, gate.y1) if vertical else (gate.x0, gate.x1)
        if len(merged) == 1 and start <= merged[0][0] and merged[0][1] <= stop:
            return vertical, *merged[0]
    return None


def end_cap_candidates(
    tech: Tech, gates: Sequence[Shape], shapes: Sequence[Shape]
) -> list[tuple[Shape, str, Shape]]:
    """The free ends of `gates`, poly that crosses the diffusion of
    `shapes`, whose end cap past it is the least (`Tech.extension` of poly
    past diffusion), each with the strip of poly that lengthens it to the
    relaxed figure (`Tech.relaxed_end_cap`), in a canonical order. An end
    is free where no more poly of the gate's net meets it, as a head
    does."""
    relaxed = tech.relaxed_end_cap()
    if relaxed is None:
        return []
    least = tech.extension("poly", "diff")
    near = _Near(_in_order(s for s in shapes if s.layer in ("poly", "diff")))
    result: list[tuple[Shape, str, Shape]] = []
    for gate in sorted(gates, key=_shape_key):
        g = gate.rect
        crossing = _crossing(g, [d.rect for d in near.near(("diff",), g, 0)])
        if crossing is None:
            continue
        vertical, low, high = crossing
        start, stop = (g.y0, g.y1) if vertical else (g.x0, g.x1)
        for end, past in (("low", low - start), ("high", stop - high)):
            if past != least:
                continue
            side = (
                ("bottom" if vertical else "left")
                if end == "low"
                else ("top" if vertical else "right")
            )
            strip = _strip(g, side, relaxed - least)
            if any(
                other.net == gate.net and other != gate and other.rect.touches(strip)
                for other in near.near(("poly",), strip, 0)
            ):
                continue
            result.append(
                (gate, end, Shape("poly", strip, gate.net, relaxed_strip=True))
            )
    return result


def _cap_blocker(room: Room, gate: Shape, strip: Shape, near: _Near) -> str:
    """What stops `gate`'s end cap's `strip` among the shapes `near` it,
    "" if nothing does: the cell's box, other nets' poly, pins and cuts
    and the abutment margins, a notch or a narrow corner with more of its
    net's poly, the poly-to-diffusion space, or an implant other than the
    one over the gate's channel, which may not touch its poly near the
    gate (`MosRules.implant_gate_poly_nm`)."""
    tech = room.tech
    if not room.box.contains(strip.rect):
        return "cell boundary"
    channels = [
        d.rect
        for d in near.near(("diff",), gate.rect, 0)
        if not d.net and d.rect.overlaps(gate.rect)
    ]
    for layer in ("nplus", "pplus"):
        if not tech.has(layer):
            continue
        for implant in near.near((layer,), strip.rect, 0):
            if implant.rect.touches(strip.rect) and not any(
                implant.rect.overlaps(channel) for channel in channels
            ):
                return OTHER_IMPLANT
    if _blocker(room, strip, (strip.rect,), near, tech.space("poly"), same_net=False):
        return "poly or cut spacing, or abutment"
    same = [
        other
        for other in near.near(("poly",), strip.rect, tech.space("poly"))
        if other.net == strip.net
    ]
    metal = [other.rect for other in same] + [strip.rect]
    # A narrow corner with any of them before a notch beside any, whichever
    # comes first.
    if any(_narrow_corner(strip.rect, other.rect) for other in same):
        return "same-net corner neck"
    if any(_notched(room, strip, other, metal) for other in same):
        return CAP_NOTCH
    if _poly_blocked(room, strip, near):
        return POLY_TO_COMP
    return ""


def end_caps(
    tech: Tech,
    gates: Sequence[Shape],
    obstacles: Sequence[Shape],
    room: Room,
    *,
    net_images: Mapping[str, str] | None = None,
    matched: Sequence[Collection[Rect]] = (),
    least_end_caps: Sequence[LeastEndCaps] = (),
) -> list[EndCap]:
    """The end caps that `gates`, a cell's own poly fingers, take among
    `obstacles` (`end_cap_candidates`), with why those not drawn aren't,
    in a canonical order. Every cap, or pair of mirrored caps, is judged
    against what is drawn, and those that stand clear of each other are
    drawn; two that don't both go without (`CONTESTED_CAP`), so that
    neither the order of the gates nor a mirror of the cell changes what
    is drawn. Mirrored caps are taken by the groups that mirroring joins
    (`_mirror_groups`), a pair, or four at the corners of a rectangle, all
    where all have room, else none; a group that isn't closed under its
    mirrors, as three of those four, goes without (`AMBIGUOUS_IMAGE`). A
    gate of a net that has another as its mirror image (`net_images`)
    takes its cap only with its mirror images' caps. The caps of a matched group's fingers
    (`matched`, each group by its members' channels) are drawn all or
    none, the groups judged together until none withholds more. A gate
    whose net a `least_end_caps` statement names takes none, and nor does
    its mirror image."""
    images = net_images or {}
    obstacles = _in_order(obstacles)
    near = _Near(obstacles)
    found = end_cap_candidates(tech, gates, obstacles)
    decided: dict[tuple[Shape, str], EndCap] = {}
    proposals: list[list[tuple[Shape, str, Shape]]] = []

    def mirrored(number: int) -> Iterable[tuple[tuple[str, int], Hashable]]:
        gate, _, strip = found[number]
        for axis, center in _stated_axes(room.box, images):
            yield (
                (axis, center),
                (
                    images.get(gate.net, gate.net),
                    _mirror(gate.rect, axis, center),
                    _mirror(strip.rect, axis, center),
                ),
            )

    keys = [(gate.net, gate.rect, strip.rect) for gate, _, strip in found]
    for mirror_group in _mirror_groups(keys, mirrored):
        group = [found[number] for number in mirror_group.numbers]
        gate, end, _ = group[0]
        if not mirror_group.closed:
            for g, e, _ in group:
                decided[(g, e)] = EndCap(g, e, None, AMBIGUOUS_IMAGE)
            continue
        if len(group) == 1 and images.get(gate.net, gate.net) != gate.net:
            decided[(gate, end)] = EndCap(gate, end, None, NO_IMAGE_CAP)
            continue
        if any(
            not s.nets or member[0].net in s.nets
            for member in group
            for s in least_end_caps
        ):
            for g, e, _ in group:
                decided[(g, e)] = EndCap(g, e, None, STATED_CAPS)
            continue
        whys = [_cap_blocker(room, g, strip, near) for g, _, strip in group]
        if not any(whys):
            # The group's strips keep their room from each other too.
            for (g, _, a), (_, _, b) in itertools.combinations(group, 2):
                if a.rect.overlaps(b.rect) or _cap_blocker(room, g, a, _Near((b,))):
                    whys = ["poly or cut spacing, or abutment"] * len(group)
                    break
        if any(whys):
            for (g, e, _), why in zip(group, whys, strict=True):
                decided[(g, e)] = EndCap(g, e, None, why or IMAGE_CAP_BLOCKED)
            continue
        proposals.append(group)
    # Of every two proposals whose strips stand too near each other, both
    # go without.
    contested: dict[int, str] = {}
    index = _Near()
    owners: list[int] = []
    gates_of: list[Shape] = []
    for number, group in enumerate(proposals):
        for g, _, strip in group:
            index.add(strip)
            owners.append(number)
            gates_of.append(g)
    for i, strip in enumerate(index.shapes):
        reach = _reach(room, "poly", tech.space("poly"))
        for j in index.indices(("poly",), strip.rect, reach):
            if j <= i or owners[j] == owners[i]:
                continue
            if _cap_blocker(room, gates_of[i], strip, _Near((index.shapes[j],))):
                for number in (owners[i], owners[j]):
                    contested.setdefault(number, CONTESTED_CAP)
    # A matched group's caps all or none, until no group withholds more:
    # a group that one of its fingers' caps leaves out withholds the rest.
    numbers = {(g, e): n for n, group in enumerate(proposals) for g, e, _ in group}
    while True:
        withheld: set[int] = set()
        for channels in matched:
            caps = [
                (g, e)
                for g, e, _ in found
                if any(g.rect.overlaps(channel) for channel in channels)
            ]
            mine = {numbers[k] for k in caps if k in numbers}
            if any(k in decided for k in caps) or mine & contested.keys():
                withheld.update(mine - contested.keys())
        if not withheld:
            break
        for number in sorted(withheld):
            contested[number] = MATCHED_CAP
    for number, group in enumerate(proposals):
        for g, e, strip in group:
            decided[(g, e)] = (
                EndCap(g, e, None, contested[number])
                if number in contested
                else EndCap(g, e, strip)
            )
    return [decided[k] for k in sorted(decided, key=lambda k: (_shape_key(k[0]), k[1]))]


def end_cap_findings(
    tech: Tech,
    gates: Sequence[Shape],
    finished: Sequence[Shape],
    room: Room,
    outcomes: Sequence[EndCap],
    statements: Sequence[LeastEndCaps],
) -> list[G13Line]:
    """G13's check of the finished cell's end caps, apart from the pass:
    each gate's free end at the least end cap (`end_cap_candidates`) with
    room for the relaxed figure alone (`_cap_blocker`), with what explains
    it: a `least_end_caps` statement, or why the pass (`outcomes`) left
    it; one that neither explains is a cap that the pass left out without
    saying why. Each finding is the gate's poly, with the relaxed and the
    least end cap."""
    relaxed = tech.relaxed_end_cap()
    if relaxed is None:
        return []
    least = tech.extension("poly", "diff")
    finished = _in_order(finished)
    near = _Near(finished)
    why = {(o.gate, o.end): o.why for o in outcomes if o.why}
    result: list[G13Line] = []
    for gate, end, strip in end_cap_candidates(tech, gates, finished):
        if _cap_blocker(room, gate, strip, near):
            continue
        stated = next(
            (s.why for s in statements if not s.nets or gate.net in s.nets), ""
        )
        if stated:
            result.append(G13Line(gate, relaxed, least, STATED_CAPS, stated, "end_cap"))
        elif (gate, end) in why:
            result.append(
                G13Line(gate, relaxed, least, OUTCOME, why[(gate, end)], "end_cap")
            )
        else:
            result.append(G13Line(gate, relaxed, least, kind="end_cap"))
    return result
