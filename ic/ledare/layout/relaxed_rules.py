"""G13's finishing of a cell's metal: wider lines and end pads at cuts.

`widen_lines` adds metal beside the cell's least-width metal lines, by
the PDK's relaxed figure, where the finished cell has room, and records
why it leaves each line that it doesn't widen by the whole figure
(`WidthOutcome`). `room_findings` is G13's check of the finished cell,
apart from that pass: each line still at the least width that has room
for the whole figure, with the statement or the pass's outcome that
explains it. `end_pads` pads the cell's cuts at the ends of narrow
lines, as the PDK's end-pad guideline asks, where room allows.

Nothing here moves a route, a pin or a child cell. The caller supplies
the shapes of the finished children as obstacles, and runs these before
the cell's final checks and freeze. Each decision is the same whatever
order the shapes were drawn in, and mirrors with the cell: a mirrored
pair of lines, or of cuts, takes the same addition, or neither does, and
so does a matched group.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.layout import abutment
from ic.ledare.layout.cell import Cell, G13Line, Pin, Shape
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.rows.declarations import Edge
from ic.ledare.layout.tech import Tech
from ic.ledare.layout.techniques import LeastWidths, NoEndPads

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
IMAGE_PAD_BLOCKED = "its mirror image's pad has no room"
CONTESTED_PAD = "a neighbouring cut's pad wants the same room, and neither takes it"
NO_IMAGE_PAD = "its net's mirror image has no cut padded alike"
POLY_TO_COMP = "poly-to-diffusion spacing"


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
    """One end pad drawn around a cut, or why it isn't."""

    cut: Shape
    line: Shape
    pad: Shape | None
    why: str = ""


@dataclass(frozen=True)
class KeepOff:
    """A gate that G13's added metal keeps off, but for the metal of the
    nets in `nets`: a `same_metal` statement's member keeps all of it
    off, and a member of a group that asks for no unrelated metal keeps
    off the metal of nets other than its terminals'."""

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
    (`keep_off`), and the larger spaces that capacitors' bottom plates
    keep (`capacitor_bases`, `capacitor_spacing`)."""

    tech: Tech
    box: Rect
    pins: Sequence[Pin] = ()
    abutting: Collection[Edge] = ()
    allowed: Mapping[Edge, Sequence[Shape]] = field(default_factory=dict)
    separations: Mapping[tuple[str, str, str], int] = field(default_factory=dict)
    keep_off: Sequence[KeepOff] = ()
    capacitor_bases: Mapping[tuple[str, Rect], int] = field(default_factory=dict)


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


def _reach(room: Room, layer: str, clearance: int) -> int:
    """How far from an addition on `layer` a shape can stop it."""
    return max(
        clearance,
        room.tech.space(layer),
        room.tech.layer(layer).wide_space_nm,
        max(room.separations.values(), default=0),
        max(room.capacitor_bases.values(), default=0),
    )


def _cut_layers(tech: Tech, layer: str) -> tuple[str, ...]:
    return tuple(
        cut.name for cut in tech.rules.cuts if layer in cut.below or layer == cut.above
    )


def _blocker(
    room: Room,
    line: Shape,
    strips: Sequence[Rect],
    near: _Near,
    clearance: int,
) -> str:
    """What stops `strips` beside `line`, "" if nothing does: the room's
    bounds; a shape of another net on the line's layer nearer than the
    clearance, or than its own space where it is wide metal, or than a
    spacing statement keeps them; a cut of another net under the
    strips; or a same-net shape that the addition would leave a notch
    or a narrow corner beside."""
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
    for pin in room.pins:
        if (
            pin.layer == line.layer
            and pin.net != line.net
            and any(strip.overlaps(pin.rect) for strip in strips)
        ):
            return f"{pin.net}'s pin"
    required = max(
        clearance,
        tech.wide_space(line.layer, min(enlarged.width, enlarged.height)),
    )
    for other in near.near(
        (line.layer, *_cut_layers(tech, line.layer)),
        enlarged,
        _reach(room, line.layer, clearance),
    ):
        if other.layer != line.layer:
            if other.net != line.net and any(
                strip.overlaps(other.rect) for strip in strips
            ):
                return f"{other.net}'s {other.layer}"
            continue
        if other.net == line.net:
            if _narrow_corner(enlarged, other.rect) and not _narrow_corner(
                line.rect, other.rect
            ):
                return f"a narrow corner with more of {line.net}"
            # Two pieces of one net that stand apart still keep the
            # layer's space, a notch where they join elsewhere, until the
            # gap between them is filled.
            same_space = max(
                tech.space(line.layer),
                room.capacitor_bases.get((line.layer, line.rect), 0),
                room.capacitor_bases.get((other.layer, other.rect), 0),
            )
            if _apart_at_all(line.rect, other.rect) and _closer(
                enlarged, other.rect, same_space
            ):
                return f"a notch in {line.net}"
            continue
        needed = max(
            required,
            tech.wide_space(other.layer, min(other.rect.width, other.rect.height)),
            room.capacitor_bases.get((line.layer, line.rect), 0),
            room.capacitor_bases.get((other.layer, other.rect), 0),
        )
        if _closer(enlarged, other.rect, needed):
            return f"{other.net}'s {other.layer}"
        pair = sorted((line.net, other.net))
        separation = room.separations.get((pair[0], pair[1], line.layer), 0)
        if separation and _apart(enlarged, other.rect) < separation:
            return f"the spacing stated between {pair[0]} and {pair[1]}"
    return ""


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
    originals = list(cell.shapes)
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
    )
    images = net_images or {}
    guarded = set(matched_nets) | {net for net, image in images.items() if image != net}
    units, alone = _units(tech, candidates, images, matched_nets, guarded, box)
    reasons: dict[Shape, str] = dict(alone)

    def stated(line: Shape) -> bool:
        return any(
            (not s.nets or line.net in s.nets)
            and (not s.layers or line.layer in s.layers)
            for s in least_widths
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
            attempt = choice.attempt
            for line, strips in zip(unit.lines, choice.strips, strict=True):
                for strip in strips:
                    cell.add(
                        line.layer, strip, line.net, line.source, relaxed_strip=True
                    )
                    near.add(Shape(line.layer, strip, line.net, line.source, True))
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
    near = obstacles if isinstance(obstacles, _Near) else _Near(obstacles)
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
    answers = {outcome.line: outcome.reason for outcome in outcomes}
    near = _Near(finished)
    result: list[G13Line] = []
    for line in sorted(lines, key=_shape_key):
        if line in completed or not full_width_room(tech, line, near, room):
            continue
        target = tech.relaxed_width(line.layer)
        assert target is not None
        statement = next(
            (
                s
                for s in least_widths
                if (not s.nets or line.net in s.nets)
                and (not s.layers or line.layer in s.layers)
            ),
            None,
        )
        drawn = tech.width(line.layer) + max(
            (w.nm for w in widenings if w.line == line and not w.partial),
            default=0,
        )
        if statement is not None:
            result.append(G13Line(line, target, drawn, STATED, statement.why))
        elif line in answers:
            result.append(G13Line(line, target, drawn, OUTCOME, answers[line]))
        else:
            result.append(G13Line(line, target, drawn))
    return result


def _span_at(
    rects: Sequence[Rect], center: int, station: int, vertical: bool
) -> tuple[int, int] | None:
    """The merged conductor span through a cut's centre at one station."""
    intervals = sorted(
        (
            (r.x0, r.x1) if vertical else (r.y0, r.y1)
            for r in rects
            if (r.y0 <= station < r.y1 if vertical else r.x0 <= station < r.x1)
        )
    )
    merged: list[tuple[int, int]] = []
    for low, high in intervals:
        if merged and low <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(high, merged[-1][1]))
        else:
            merged.append((low, high))
    return next((span for span in merged if span[0] <= center < span[1]), None)


def _landing_components(
    rects: Sequence[Rect], cut: Rect
) -> tuple[tuple[Rect, ...], ...]:
    """Connected metal polygons at a cut, as the end-pad guideline's deck
    visits them."""
    remaining = list(rects)
    components: list[tuple[Rect, ...]] = []
    while seed := next((r for r in remaining if r.overlaps(cut)), None):
        remaining.remove(seed)
        component = [seed]
        pending = [seed]
        while pending:
            near = pending.pop()
            joined = [
                r
                for r in remaining
                if r.x0 <= near.x1
                and near.x0 <= r.x1
                and r.y0 <= near.y1
                and near.y0 <= r.y1
            ]
            for rect in joined:
                remaining.remove(rect)
                component.append(rect)
                pending.append(rect)
        components.append(tuple(component))
    return tuple(components)


def end_pad_candidates_at_cut(
    tech: Tech, cut: Shape, shapes: Sequence[Shape]
) -> list[tuple[Shape, Shape]]:
    """The ends of narrow lines at `cut`, as the PDK's end-pad guideline
    reads them, on the conductors that it names for the cut
    (`Tech.end_pad_layers`), each with the pad that it asks for there:
    the end of a line at most twice the cut's width, widened by the cut's
    end enclosure on each side, and about the cut."""
    result: list[tuple[Shape, Shape]] = []
    for layer in tech.end_pad_layers(cut.layer):
        connected = [
            shape.rect
            for shape in shapes
            if shape.layer == layer and shape.net == cut.net
        ]
        c = cut.rect
        excess = tech.enclosure(layer, cut.layer).ends
        for rects in _landing_components(connected, c):
            for vertical in (True, False):
                center = c.cx if vertical else c.cy
                at = c.cy if vertical else c.cx
                first = c.y0 - 500 if vertical else c.x0 - 500
                last = c.y1 + 500 if vertical else c.x1 + 500
                near = _span_at(rects, center, at, vertical)
                remote = [
                    _span_at(rects, center, first, vertical),
                    _span_at(rects, center, last, vertical),
                ]
                if near is None or sum(span is not None for span in remote) != 1:
                    continue
                span = next(span for span in remote if span is not None)
                assert span is not None
                cut_width = c.width if vertical else c.height
                if span[1] - span[0] > 2 * cut_width:
                    continue
                if span[0] - near[0] >= excess and near[1] - span[1] >= excess:
                    continue
                # The far side must end within 150 nm of the cut, as the
                # package's end-landing reading requires.
                continuing_after = remote[0] is not None
                if vertical:
                    corridor = (
                        Rect(c.x0 - 1000, c.y1 + 150, c.x1 + 1000, c.y1 + 500)
                        if continuing_after
                        else Rect(c.x0 - 1000, c.y0 - 500, c.x1 + 1000, c.y0 - 150)
                    )
                    line_rect = Rect(
                        span[0],
                        min(c.y0, first if continuing_after else last),
                        span[1],
                        max(c.y1, first if continuing_after else last),
                    )
                    pad_rect = Rect(
                        span[0] - excess,
                        c.y0 - excess,
                        span[1] + excess,
                        c.y1 + excess,
                    )
                else:
                    corridor = (
                        Rect(c.x1 + 150, c.y0 - 1000, c.x1 + 500, c.y1 + 1000)
                        if continuing_after
                        else Rect(c.x0 - 500, c.y0 - 1000, c.x0 - 150, c.y1 + 1000)
                    )
                    line_rect = Rect(
                        min(c.x0, first if continuing_after else last),
                        span[0],
                        max(c.x1, first if continuing_after else last),
                        span[1],
                    )
                    pad_rect = Rect(
                        c.x0 - excess,
                        span[0] - excess,
                        c.x1 + excess,
                        span[1] + excess,
                    )
                if any(rect.overlaps(corridor) for rect in rects):
                    continue
                least = tech.width(layer)
                if pad_rect.width < least:
                    pad_rect = Rect.centered(
                        pad_rect.cx, pad_rect.cy, least, pad_rect.height
                    )
                if pad_rect.height < least:
                    pad_rect = Rect.centered(
                        pad_rect.cx, pad_rect.cy, pad_rect.width, least
                    )
                result.append(
                    (Shape(layer, line_rect, cut.net), Shape(layer, pad_rect, cut.net))
                )
    return result


def _pad_blocker(room: Room, pad: Shape, near: _Near) -> str:
    """What stops `pad` among the shapes `near` it, "" if nothing does."""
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
    if any(
        _apart_at_all(pad.rect, shape.rect)
        and _closer(
            pad.rect,
            shape.rect,
            max(
                tech.space(pad.layer),
                room.capacitor_bases.get((shape.layer, shape.rect), 0),
            ),
        )
        for shape in same
    ):
        return "same-net notch spacing"
    if _blocker(room, pad, (pad.rect,), near, tech.space(pad.layer)):
        return "metal or cut spacing, or abutment"
    if pad.layer == "poly":
        # A poly pad keeps the PDK's poly-to-diffusion space from
        # diffusion and taps alike, and never covers either, which would
        # make a gate.
        for layer in ("diff", "tap"):
            if not tech.has(layer):
                continue
            space = tech.space("poly", layer)
            if any(
                _closer(pad.rect, shape.rect, space)
                for shape in near.near((layer,), pad.rect, space)
            ):
                return POLY_TO_COMP
    return ""


def end_pad_room(
    tech: Tech,
    cut: Shape,
    line: Shape,
    pad: Shape,
    obstacles: Sequence[Shape],
    room: Room,
) -> EndPad:
    """Judge one cut's end pad among `obstacles` without moving either."""
    why = _pad_blocker(room, pad, _Near(obstacles))
    return EndPad(cut, line, None if why else pad, why)


def end_pads(
    tech: Tech,
    cuts: Sequence[Shape],
    obstacles: Sequence[Shape],
    room: Room,
    *,
    net_images: Mapping[str, str] | None = None,
    no_end_pads: Sequence[NoEndPads] = (),
) -> list[EndPad]:
    """The end pads that `cuts` take among `obstacles`, at the ends of
    narrow lines (`end_pad_candidates_at_cut`), with why those not drawn
    aren't: the latest outcome of each cut's end on a conductor, along or
    across x, in a canonical order. A pad can make a neighbouring cut the
    new end of a narrow line, or change the line that it reads, so the
    cuts are read again, up to four times, until no pad is added; an end
    whose line hasn't changed isn't judged again. In each reading, every
    pad, or pair of mirrored pads, is judged against what is drawn so
    far, and those that stand clear of each other are drawn; two that
    don't both go without (`CONTESTED_PAD`), so that neither the order of
    the cuts nor a mirror of the cell changes what is drawn. A cut on a
    net that has another as its mirror image (`net_images`) takes its
    pad only with its mirror image's, at the mirrored cut, both where
    both have room, else neither; one without a mirrored pad takes none.
    A cut whose line a `no_end_pads` statement covers, by its net and
    conductor, takes none, and nor does its mirror image."""
    images = net_images or {}
    near = _Near(obstacles)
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

    def stated(line: Shape) -> bool:
        return any(
            (not s.nets or line.net in s.nets)
            and (not s.layers or line.layer in s.layers)
            for s in no_end_pads
        )

    def mirrored(a: tuple[Shape, Shape, Shape], b: tuple[Shape, Shape, Shape]) -> bool:
        return (
            b[0].net == images.get(a[0].net, a[0].net)
            and b[0].layer == a[0].layer
            and b[1].layer == a[1].layer
            and any(
                b[0].rect == _mirror(a[0].rect, axis, center)
                and b[2].rect == _mirror(a[2].rect, axis, center)
                for axis, center in _mirror_axes(room.box)
            )
        )

    for _ in range(4):
        found = [
            (cut, line, pad)
            for cut in ordered
            for line, pad in end_pad_candidates_at_cut(tech, cut, by_net[cut.net])
            if key(cut, line) not in decided or decided[key(cut, line)].line != line
        ]
        handled: set[int] = set()
        # The groups of one or two pads that fit among what is drawn so
        # far, which this reading draws unless they stand too near another.
        proposals: list[list[tuple[Shape, Shape, Shape, str]]] = []
        for number, candidate in enumerate(found):
            if number in handled:
                continue
            handled.add(number)
            cut, line, _ = candidate
            image = next(
                (
                    other
                    for other in range(number + 1, len(found))
                    if other not in handled and mirrored(candidate, found[other])
                ),
                None,
            )
            group = [candidate]
            if image is not None:
                handled.add(image)
                group.append(found[image])
            elif images.get(cut.net, cut.net) != cut.net:
                decided[key(cut, line)] = EndPad(cut, line, None, NO_IMAGE_PAD)
                continue
            if any(stated(member[1]) for member in group):
                for c, l, _ in group:
                    decided[key(c, l)] = EndPad(c, l, None, STATED_PADS)
                continue
            # A pad that the metal there already covers needs no drawing,
            # and leaves its mirror image's to its own room.
            whys = [_pad_blocker(room, p, near) for _, _, p in group]
            if len(group) == 2 and not any(why not in ("", COVERED) for why in whys):
                # The two pads keep their room from each other too.
                for i, (_, _, p) in enumerate(group):
                    other = group[1 - i][2]
                    if not whys[i] and _blocker(
                        room, p, (p.rect,), _Near((other,)), tech.space(p.layer)
                    ):
                        whys[i] = "metal or cut spacing, or abutment"
            if any(why not in ("", COVERED) for why in whys):
                for (c, l, _), why in zip(group, whys, strict=True):
                    decided[key(c, l)] = EndPad(c, l, None, why or IMAGE_PAD_BLOCKED)
                continue
            proposals.append(
                [(c, l, p, why) for (c, l, p), why in zip(group, whys, strict=True)]
            )
        contested = _contested_pads(room, proposals)
        added = False
        for number, members in enumerate(proposals):
            for c, l, p, why in members:
                if number in contested:
                    decided[key(c, l)] = EndPad(c, l, None, CONTESTED_PAD)
                elif why:
                    decided[key(c, l)] = EndPad(c, l, None, why)
                else:
                    decided[key(c, l)] = EndPad(c, l, p)
                    near.add(p)
                    by_net[p.net].append(p)
                    added = True
        if not added:
            break
    return [
        decided[k]
        for k in sorted(decided, key=lambda k: (_shape_key(k[0]), k[1], k[2]))
    ]


def _contested_pads(
    room: Room, proposals: Sequence[Sequence[tuple[Shape, Shape, Shape, str]]]
) -> set[int]:
    """The groups among `proposals`, by number, whose pads to draw stand
    too near another group's: of another net, nearer than the layer's
    space, or of the same net, leaving a notch or a narrow corner."""
    index = _Near()
    owners: list[int] = []
    for number, members in enumerate(proposals):
        for _, _, pad, why in members:
            if not why:
                index.add(pad)
                owners.append(number)
    found: set[int] = set()
    for number, members in enumerate(proposals):
        for _, _, pad, why in members:
            if why:
                continue
            space = room.tech.space(pad.layer)
            for i in index.indices(
                (pad.layer,), pad.rect, _reach(room, pad.layer, space)
            ):
                other = owners[i]
                if other <= number:
                    continue
                theirs = index.shapes[i]
                if any(
                    _pad_blocker(room, a, _Near((b,))) not in ("", COVERED)
                    for a, b in ((pad, theirs), (theirs, pad))
                ):
                    found.update((number, other))
    return found
