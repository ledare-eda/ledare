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

The room that the passes add metal in is the crate `relaxed_room`
(finish/relaxed_room.rs), which this module calls through
ledare.layout._core (proposals/layout_in_rust.md, step 4): what stops an
addition (`_blocker`), how far a shape can (`_reach`), the drawn space
(`drawn_space`) and a MIM plate's reading (`near_plate`, `_plate_breaks`).
`Room` reads itself into it once, and `_Near` is its index, which gives
back the shapes that it was given. They take exactly what they state:
`Room`'s `tech` a `Tech`, `box` a `Rect`, `pins` a list or a tuple of
`Pin`s, `abutting` a frozenset, a set, a list or a tuple of strs,
`allowed` a dict of str to a list or a tuple of `Shape`s, `separations` a
dict of tuples of three strs to ints, `keep_off` a list or a tuple of
`KeepOff`s, `capacitor_bases` a dict of tuples of a str and a `Rect` to
ints, `least_spaces` a list or a tuple of `LeastSpaces`, `deck_plates` a
list or a tuple of `DeckPlate`s and `plate_metal` a list or a tuple of
`Shape`s, each exactly its class; `drawn_space`'s layer and nets strs;
and `_Near`'s shapes `Shape`s. Anything else is a TypeError that names its
type, calling nothing of it: each set of shapes is exactly a list or a
tuple of them, or a cell's own list of them (`Shapes`), and of other values
exactly a list or a tuple, which a binding reads as given, so that no other
container's code runs, a list's subclass's among them. Names are valid
Unicode text: a lone surrogate is a UnicodeEncodeError. A length is an int of 64 bits: past
them, an OverflowError. The width pass is the crate `relaxed_widths`
(finish/relaxed_widths.rs): `widen_lines`, `least_width_lines`,
`full_width_room` and `room_findings`, which take exactly `cell` a `Cell`,
`tech` a `Tech`, `obstacles`, `shapes`, `lines` and `finished` `Shape`s,
`net_images` a dict of str to str, `matched_nets` a frozenset, a set, a
list or a tuple of strs, `least_widths` `LeastWidths`, `widenings`
`Widening`s and `outcomes` `WidthOutcome`s; a line comes back by its place
among the shapes given, which this maps to its own, and adds the strips
that the pass finds to the cell. Of shapes that `_shape_key` ties, a drawn
one comes before a relaxed strip; the width pass's candidates are drawn
lines alone, so none of them tie. The pads' rounds read the crate
`relaxed_fill` (finish/relaxed_fill.rs): the landings at a cut
(`end_pad_candidates_at_cut`, `enclosure_candidates_at_cut`, `draws_end`,
and `Landings`, which they read as data), what stops a pad (`pad_blocker`,
`_poly_blocked`, `on_pin`), the same-net notches (`_notched`,
`same_near`) and their fill (`_notch_fill`), which take exactly `tech` a
`Tech`, a cut, a pad and the shapes `Shape`s, `metal` a list or a tuple of
`Rect`s, `near` a `_Near`, `joined` a `_Joined`, and `Landings`' `reading`
"end_pads" or "enclosures", `drawn` a dict of tuples of two strs to lists
or tuples of tuples of a str and a `Rect`, and `directed` a bool. A
reading of the landings takes the shapes as given, and walks them once,
reading each shape's layer, and on the conductors where it reads landings
its net: a lone surrogate in either is a UnicodeEncodeError. Where it reads
no conductor at the cut, the end pads' where the PDK's guideline names none
there, or the enclosures' where the rules give the cut no relaxed
enclosure, it reads, and so refuses, none of them, as a cell reads them at
each of its cuts among the cut's net. A shape
of `near` comes back by its place there, which this maps to its own, and a
fill is a relaxed strip, which a drawn shape that `_shape_key` ties comes
before. The pads' rounds, their finishing and the relaxed enclosures' check
are the crate `relaxed_pads` (finish/relaxed_pads.rs): `end_pads`,
`enclosure_findings` and `covers`, which take exactly `cuts`, `obstacles`
and `finished` `Shape`s, `net_images` a dict of str to str,
`matched_groups` a list or a tuple of lists or tuples of a frozenset, a set,
a list or a tuple of strs, `no_end_pads` `NoEndPads` or `LeastEnclosures`,
`no_notch_fill` `NoNotchFill`, `statements` `LeastEnclosures`, `outcomes`
`EndPad`s, `stated_why` a str, `keep_pins` and `match_pads` bools and
`cut_vias` a dict of tuples of a layer and a `Rect` to strs or None; a cut
comes back by its place among those given, and `candidates` is read as data
where it is a `Landings` or one of this module's two readings, any other
callable called back with the `Tech`, the cut given and its net's shapes,
made anew. The small helpers that the passes share
with the crates (`_offsets`, `_closer`, `_narrow_corner`, `_strip`,
`_mirror`, ...) stay here with them until the last pass moves.
"""

from __future__ import annotations

import itertools
import math
from collections import defaultdict
from collections.abc import (
    Callable,
    Collection,
    Hashable,
    Iterable,
    Mapping,
    Sequence,
)
from dataclasses import dataclass, field
from typing import cast

from ledare.layout import _core
from ledare.layout.cell import Cell, G13Line, Pin, Shape
from ledare.layout.cell import Shapes as CellShapes
from ledare.layout.geometry import Rect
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

# The shapes that the passes take: exactly a list or a tuple of `Shape`s, or a
# cell's own list of them, which a binding reads as given (`_listed`).
Shapes = list[Shape] | tuple[Shape, ...] | CellShapes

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
# net's metal too (the room's `near_plate`).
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
# the room between them when it was judged (`withdrawn_notches`).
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
    keeps, of whatever net (`near_plate`), with the metal drawn on and
    near them (`plate_metal`). A room reads all of it once, when it is
    made, the tech's `least_rows` among it, which the drawn spaces read: a
    change to them after reaches no room made before it, so make a new
    room after one, as `Layout._relax` makes its rooms after every change
    of the layout's options."""

    tech: Tech
    box: Rect
    pins: Collection[Pin] = ()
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
    # The room read by the crate `relaxed_room`, once (`__post_init__`).
    _reading: _core.RelaxedRoom = field(init=False, repr=False, compare=False)

    def __post_init__(self) -> None:
        reading = _core.RelaxedRoom(
            self.tech,
            self.box,
            self.pins,
            self.abutting,
            self.allowed,
            self.separations,
            self.keep_off,
            self.capacitor_bases,
            self.least_spaces,
            self.deck_plates,
            self.plate_metal,
        )
        object.__setattr__(self, "_reading", reading)


def drawn_space(room: Room, layer: str, a: str, b: str) -> int:
    """The space at which the layout draws nets `a`'s and `b`'s metal apart
    on `layer`: Ledare's relaxed space (`Tech.relaxed_space`) between two
    nets, but the least where a `least_spaces` statement covers the pair,
    on a PDK without the figure, or for one net (the crate
    `relaxed_room`'s `drawn_space`)."""
    return _core.relaxed_drawn_space(_reading(room), layer, a, b)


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


# Shapes by layer and by the squares of a grid that they overlap, so that a
# query reads only the shapes near a rectangle, in the order in which they
# were added: `add`, `indices`, `near` and `shapes`, the shapes as given
# (the crate `relaxed_room`'s `Near`).
_Near = _core.RelaxedNear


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


def least_width_lines(tech: Tech, shapes: Shapes) -> list[Shape]:
    """The metal lines among `shapes`, exactly a list or a tuple of
    `Shape`s or a cell's own list of them (`Shapes`), at exactly their
    layer's least width, longer than wide, that G13 reads, in a canonical
    order: none of G13's own additions (the crate `relaxed_widths`)."""
    _tech(tech)
    shapes = _shapes(shapes, "shapes")
    return [shapes[i] for i in _core.relaxed_least_width_lines(tech._core, shapes)]


def _strip(rect: Rect, side: str, nm: int) -> Rect:
    if side == "left":
        return Rect(rect.x0 - nm, rect.y0, rect.x0, rect.y1)
    if side == "right":
        return Rect(rect.x1, rect.y0, rect.x1 + nm, rect.y1)
    if side == "bottom":
        return Rect(rect.x0, rect.y0 - nm, rect.x1, rect.y0)
    return Rect(rect.x0, rect.y1, rect.x1, rect.y1 + nm)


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
    """How far from an addition on `layer` a shape can stop it (the crate
    `relaxed_room`'s `reach`)."""
    return _core.relaxed_reach(_reading(room), layer, clearance)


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


def _plate_breaks(room: Room, added: Shapes) -> set[int]:
    """The additions, by their place in `added`, that stand in a violation
    of a MIM capacitor's space between its bottom plate as its decks grow
    it and the other metal of its layer, read on the geometry that G13
    leaves, the metal drawn before (`Room.plate_metal`) and every addition
    alike: the guarantee, where `near_plate`, which judges each addition
    as it is proposed, among what it reads then, is a filter
    (decisions/layout_library.md, "A finished cell draws G13's wider metal
    lines ..."). Every addition that such a pair owes itself to is
    returned, the piece's and those that grew the region, with every
    addition of the same layer and rectangle as one of them; a pair that
    owes none is the geometry's before G13, which the deck finds whatever
    G13 draws. Withholding an addition that bridged metal to the plate can
    leave that metal out of it, near it, and a region reached through two
    additions owes one of them: the caller reads again until none breaks
    it (the crate `relaxed_room`'s `plate_breaks`)."""
    return set(_core.relaxed_plate_breaks(_reading(room), _listed(added, "added")))


def _blocker(
    room: Room,
    line: Shape,
    strips: list[Rect] | tuple[Rect, ...],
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
    `near_plate`), last, so that what else stops them keeps its words. Of
    several pins, the first by net; of several shapes, the first by net,
    then layer, then the check that it fails, so that neither the order of
    drawing nor a mirror of the cell changes what this names (the crate
    `relaxed_room`'s `blocker`)."""
    return _core.relaxed_blocker(
        _reading(room), line, _listed(strips, "strips"), near, clearance, same_net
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


def widen_lines(
    cell: Cell,
    tech: Tech,
    obstacles: Shapes,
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
    cell, after all its own drawing and its child cells have finished
    (the crate `relaxed_widths`, which this adds the strips that it
    finds to `cell` for, in its order).
    """
    if type(cell) is not Cell:
        raise TypeError(f"cell must be a Cell, not {_type_name(cell)}")
    _tech(tech)
    if not tech.rules.HasField("relaxed_line_width_percent"):
        return []
    obstacles = _in_order(_shapes(obstacles, "obstacles"))
    originals = _in_order(cell.shapes)
    room = Room(
        tech,
        cell.bbox,
        cell.pins,
        abutting,
        {} if allowed is None else allowed,
        {} if separations is None else separations,
        keep_off,
        capacitor_spacing(tech, obstacles),
        least_spaces,
        *grown_plates(tech, obstacles),
    )
    widened, found = _core.relaxed_widen(
        _reading(room),
        originals,
        obstacles,
        {} if net_images is None else net_images,
        matched_nets,
        least_widths,
    )
    result: list[Widening] = []
    for number, strips, nm, partial in widened:
        line = originals[number]
        for strip in strips:
            cell.add(line.layer, strip, line.net, line.source, relaxed_strip=True)
        result.append(Widening(line, tuple(strips), nm, partial))
    if outcomes is not None:
        outcomes.extend(WidthOutcome(originals[number], why) for number, why in found)
    return result


def full_width_room(
    tech: Tech,
    line: Shape,
    obstacles: Shapes | _Near,
    room: Room,
) -> bool:
    """Whether `line` has room for the whole relaxed figure among
    `obstacles`, split or on either side alone, whatever pairing or
    matching would ask of it (the crate `relaxed_widths`)."""
    _tech(tech)
    near = (
        obstacles
        if isinstance(obstacles, _Near)
        else _Near(_in_order(_shapes(obstacles, "obstacles")))
    )
    return _core.relaxed_full_width_room(tech._core, _reading(room), line, near)


def room_findings(
    tech: Tech,
    lines: Shapes,
    widenings: list[Widening] | tuple[Widening, ...],
    outcomes: list[WidthOutcome] | tuple[WidthOutcome, ...],
    finished: Shapes,
    room: Room,
    least_widths: Sequence[LeastWidths] = (),
) -> list[G13Line]:
    """G13's check: each of `lines`, a cell's least-width lines as it drew
    them, that the finished cell (`finished`, its shapes and its
    children's) leaves below the whole relaxed figure although it has
    room for it (`full_width_room`), apart from the width pass's pairing
    and matching. Each names what explains it: the block's `least_widths`
    statement that covers it (`STATED`), else the pass's outcome for it
    (`OUTCOME`), else nothing, which the sign-off fails (the crate
    `relaxed_widths`)."""
    _tech(tech)
    lines = _shapes(lines, "lines")
    widened = []
    for widening in _listed(widenings, "widenings"):
        if type(widening) is not Widening:
            raise TypeError(f"widenings must be Widenings, not {_type_name(widening)}")
        widened.append((widening.line, widening.nm, widening.partial))
    answers = []
    for outcome in _listed(outcomes, "outcomes"):
        if type(outcome) is not WidthOutcome:
            raise TypeError(
                f"outcomes must be WidthOutcomes, not {_type_name(outcome)}"
            )
        answers.append((outcome.line, outcome.reason))
    near = _Near(_in_order(_shapes(finished, "finished")))
    result: list[G13Line] = []
    for number, target, drawn, kind, why in _core.relaxed_room_findings(
        tech._core, _reading(room), lines, widened, answers, near, least_widths
    ):
        line = lines[number]
        if kind == 1:
            result.append(G13Line(line, target, drawn, STATED, why))
        elif kind == 2:
            result.append(G13Line(line, target, drawn, OUTCOME, why))
        else:
            result.append(G13Line(line, target, drawn))
    return result


# `type`'s own descriptor of `__name__`, which reads a class's own name,
# where `type(value).__name__` asks its metaclass, whose code may run.
_TYPE_NAME = type.__dict__["__name__"]


def _type_name(value: object) -> str:
    """The name of `value`'s type, its own, which no metaclass answers for,
    so that a refusal runs none of the value's code."""
    return _TYPE_NAME.__get__(type(value))


def _tech(tech: Tech) -> None:
    """A TypeError that names its type for a `tech` that isn't a `Tech`."""
    if type(tech) is not Tech:
        raise TypeError(f"tech must be a Tech, not {_type_name(tech)}")


def _listed[T](values: Iterable[T], what: str) -> Sequence[T]:
    """`values`, exactly a list, a tuple or a cell's own list of shapes,
    which a binding reads as it is, else a TypeError that names its type,
    before anything reads it: so that no container's own code runs, a
    list's subclass's among them (!1203's review)."""
    kind = type(values)
    if kind is not list and kind is not tuple and kind is not CellShapes:
        raise TypeError(f"{what} must be a list or a tuple, not {_type_name(values)}")
    # A list, a tuple or a cell's list of shapes, each a sequence.
    return cast(Sequence[T], values)


def _reading(room: Room) -> _core.RelaxedRoom:
    """`room`'s reading in the crate `relaxed_room`, or a TypeError that
    names its type for a `room` that isn't a `Room`, before anything reads
    it."""
    if type(room) is not Room:
        raise TypeError(f"room must be a Room, not {_type_name(room)}")
    return room._reading


def _shapes(shapes: Iterable[Shape], what: str) -> list[Shape]:
    """`shapes`, exactly a list or a tuple, as a list, each exactly a
    `Shape`, else a TypeError that names its type, before anything reads
    them."""
    found = list(_listed(shapes, what))
    for shape in found:
        if type(shape) is not Shape:
            raise TypeError(f"{what} must be Shapes, not {_type_name(shape)}")
    return found


def end_pad_candidates_at_cut(
    tech: Tech, cut: Shape, shapes: Shapes
) -> list[tuple[Shape, Shape]]:
    """The ends of narrow lines at `cut`, as the PDK's end-pad guideline
    reads them, on the conductors that it names for the cut
    (`Tech.end_pad_layers`), each with the pad that it asks for there:
    the end of a line at most twice the cut's width, widened by the cut's
    end enclosure on each side, and about the cut. The reading is the crate
    `end_pads`' (`Tech.end_pad_candidates`), which the routing lowering's
    rooms of the end pads read too (decisions/routing.md, "The
    lowering keeps the room of the end pad ..."), through the crate
    `relaxed_fill`."""
    _tech(tech)
    return [
        (Shape(layer, line, cut.net), Shape(layer, pad, cut.net))
        for layer, line, pad in _core.relaxed_end_pad_candidates(
            tech._core, cut, _listed(shapes, "shapes")
        )
    ]


def draws_end(metal: Rect, line: Rect, cut: Rect) -> bool:
    """Whether `metal` is of the metal from which the end-pad reading takes
    `line`, the end of a narrow line at `cut` as it gives it
    (`end_pad_candidates_at_cut`): it stands at the line's far station,
    past the cut along the line, across the line's span there (end_pads.rs'
    `span_at`). The drawing that drew such metal draws the end; one whose
    metal only meets the cut, a via's landing or a pad, doesn't (the crate
    `relaxed_fill`)."""
    return _core.relaxed_draws_end(metal, line, cut)


@dataclass(frozen=True)
class Landings:
    """A reading of the landings at a cut that G13's finishing pads, as
    `end_pads`' `candidates` and the enclosures' reading: `reading`
    "end_pads" (`end_pad_candidates_at_cut`) or "enclosures"
    (`enclosure_candidates_at_cut`), where each landing that another
    drawing's metal draws, alone or with the cell's own, carries that
    drawing's path (`Shape.scope` of its line), at any cut, the cell's own
    or another drawing's, so that no statement of the cell's explains it
    (`covers`): the cell explains only a landing that it draws alone.
    `drawn` is the metal of the cell and of what it places, a dict of
    tuples of a layer and a net to lists of tuples of the path of the
    drawing that drew a piece, "" for the cell's own, and its `Rect`. A
    drawing draws a landing where, if `directed`, its metal stands at the
    line's far station (`draws_end`); else where its metal meets the cut on
    the landing's metal. The cell may still pad another's end where it has
    room, as its own judgment. Called as a function of a `Tech`, a cut and
    the shapes about it; the crate `relaxed_fill` reads it as data."""

    reading: str
    drawn: Mapping[tuple[str, str], Sequence[tuple[str, Rect]]]
    directed: bool
    # The crate's reading of it, once: a cell reads its landings at each of
    # its cuts.
    _reading: _core.RelaxedLandings = field(init=False, repr=False, compare=False)

    def __post_init__(self) -> None:
        reading = _core.RelaxedLandings(self.reading, self.drawn, self.directed)
        object.__setattr__(self, "_reading", reading)

    def __call__(
        self, tech: Tech, cut: Shape, shapes: Shapes
    ) -> list[tuple[Shape, Shape]]:
        _tech(tech)
        return [
            (Shape(layer, line, cut.net, scope=scope), Shape(layer, pad, cut.net))
            for layer, line, pad, scope in _core.relaxed_landings(
                tech._core, self._reading, cut, _listed(shapes, "shapes")
            )
        ]


def _notched(room: Room, a: Shape, b: Shape, metal: Sequence[Rect]) -> bool:
    """Whether two shapes of one net on a layer leave a notch between them,
    as the PDK's space rule reads one: apart, nearer than the layer's
    space, and the room between them not wholly covered by `metal`, the
    net's metal there, which would join them (the crate `relaxed_fill`)."""
    return _core.relaxed_notched(_reading(room), a, b, metal)


def _poly_blocked(room: Room, shape: Shape, near: _Near) -> bool:
    """Whether a poly shape stands nearer to diffusion or a tap than the
    space at which the layout draws poly from them (`Tech.drawn_space`,
    GF180MCU's DFM.7 and DFM.8 beyond the PDK's least, but where a block
    keeps the rows' poly at the least), or covers either, which would make
    a gate (the crate `relaxed_fill`)."""
    return _core.relaxed_poly_blocked(_reading(room), shape, near)


def _pieces_of(joined: _Joined) -> _core.Joined:
    """`joined`'s pieces in Rust, or a TypeError that names its type for a
    `joined` that isn't a `_Joined`, before anything reads it."""
    if type(joined) is not _Joined:
        raise TypeError(f"joined must be a _Joined, not {_type_name(joined)}")
    return joined._joined


def _notch_fill(
    room: Room, new: Shapes, near: _Near, joined: _Joined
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
    can't tell of its children's. Each fill is a relaxed strip of the
    net's metal (the crate `relaxed_fill`)."""
    fills, why = _core.relaxed_notch_fill(
        _reading(room), _shapes(new, "new"), near, _pieces_of(joined)
    )
    return (
        tuple(
            Shape(layer, rect, net, relaxed_strip=True) for layer, rect, net in fills
        ),
        why,
    )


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
    (`Layout._relax`): a cell explains only a landing that it draws (the
    crate `relaxed_pads`)."""
    return _core.relaxed_covers(statement, line, cut, cut_vias)


def end_pads(
    tech: Tech,
    cuts: Shapes,
    obstacles: Shapes,
    room: Room,
    *,
    net_images: Mapping[str, str] | None = None,
    matched_groups: Sequence[Sequence[Collection[str]]] = (),
    no_end_pads: Sequence[NoEndPads | LeastEnclosures] = (),
    no_notch_fill: Sequence[NoNotchFill] = (),
    candidates: Callable[
        [Tech, Shape, list[Shape]], list[tuple[Shape, Shape]]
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
    tied to it (`withdrawn_notches`); and the outcome of an end left
    without a pad stands only where the finished drawing still reads the
    end there (`still_ends`), as a pad drawn after it was judged may
    cover it, so that every outcome is of an end of the finished cell. In
    each
    reading, every pad, or pair of mirrored pads, is judged against what
    is drawn so far, and those that stand clear of each other are drawn;
    pads of one net that would leave a notch between them are filled
    together, and two that stand too near otherwise both go without
    (`contested_pads`), so that neither the order of the cuts nor a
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
    (`match_fills`). A cut whose line a `no_end_pads`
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
    layout never depends on its parent. The rounds, their finishing and the
    mirror groups are the crate `relaxed_pads`, which reads `candidates`
    as data where it is a `Landings` or one of this module's two readings,
    and calls any other back."""
    _tech(tech)
    cuts = _shapes(cuts, "cuts")
    found = _core.relaxed_end_pads(
        tech,
        tech._core,
        _reading(room),
        cuts,
        _in_order(_shapes(obstacles, "obstacles")),
        {} if net_images is None else net_images,
        matched_groups,
        no_end_pads,
        no_notch_fill,
        _landings_of(candidates),
        stated_why,
        keep_pins,
        match_pads,
        cut_vias,
    )
    return [
        EndPad(cuts[number], line, pad, why, tuple(fills))
        for number, line, pad, why, fills in found
    ]


# The module's two readings of the landings at a cut, as `Landings` with no
# drawings, so that a line carries no drawing's path, as theirs carry none.
_END_PADS = _core.RelaxedLandings("end_pads", {}, True)
_ENCLOSURES = _core.RelaxedLandings("enclosures", {}, False)


def _landings_of(
    candidates: Callable[[Tech, Shape, list[Shape]], list[tuple[Shape, Shape]]],
) -> object:
    """What the crate reads of `candidates`: a `Landings`' reading, or the
    module's own readings' as one with no drawings; any other callable as
    it is, which the crate calls back."""
    if type(candidates) is Landings:
        return candidates._reading
    if candidates is end_pad_candidates_at_cut:
        return _END_PADS
    if candidates is enclosure_candidates_at_cut:
        return _ENCLOSURES
    return candidates


def enclosure_candidates_at_cut(
    tech: Tech, cut: Shape, shapes: Shapes
) -> list[tuple[Shape, Shape]]:
    """The landings of `cut` on the metals that enclose it whose
    enclosure falls short of the relaxed figure (`Tech.relaxed_enclosure`)
    on a side, or at both of each pair of opposite sides, the ends, each
    with the pad that relaxes it there: the cut grown by the relaxed
    ends' figure on the pair that needs the less, left and right where
    they tie, and by the sides' elsewhere, and spanning what the landing
    covers within the ends' figure of the cut. A landing reads as the metal of
    the cut's net about it, how far it covers past each side (the crate
    `relaxed_fill`)."""
    _tech(tech)
    return [
        (Shape(layer, landing, cut.net), Shape(layer, pad, cut.net))
        for layer, landing, pad in _core.relaxed_enclosure_candidates(
            tech._core, cut, _listed(shapes, "shapes")
        )
    ]


def enclosure_findings(
    tech: Tech,
    cuts: Shapes,
    finished: Shapes,
    room: Room,
    outcomes: Sequence[EndPad],
    statements: Sequence[LeastEnclosures],
    candidates: Callable[
        [Tech, Shape, list[Shape]], list[tuple[Shape, Shape]]
    ] = enclosure_candidates_at_cut,
) -> list[G13Line]:
    """G13's check of the finished cell's relaxed enclosures, apart from
    the pass: each of `cuts`' landings whose enclosure falls short of the
    relaxed figure, with room for the pad that relaxes it alone
    (`enclosure_candidates_at_cut`, `pad_blocker`, `_notch_fill`), with
    what explains it: a `least_enclosures` statement, or why the pass
    (`outcomes`) left it; a finding that neither explains is a pad that
    the pass left out without saying why. Each finding is the cut on the
    metal's layer, with the relaxed ends' figure and the enclosure that
    its nearer ends reach. No statement explains a cut that a subcell
    that the cell places drew, by its scope (`covers`). The landings are
    those that `candidates` reads, by default all of the cut's
    (`enclosure_candidates_at_cut`); a cell reads those of its own drawing
    alone at a cut that another drawing drew (`Layout._relax`). The crate
    `relaxed_pads`."""
    _tech(tech)
    cuts = _shapes(cuts, "cuts")
    return [
        G13Line(line, target, drawn, statement, why, "enclosure")
        for line, target, drawn, statement, why in _core.relaxed_enclosure_findings(
            tech,
            tech._core,
            _reading(room),
            cuts,
            _in_order(_shapes(finished, "finished")),
            outcomes,
            statements,
            _landings_of(candidates),
        )
    ]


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
