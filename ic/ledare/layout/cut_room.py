"""Where cuts fit within the shapes that a cut lands on, by a PDK's
enclosures and spaces: where the lowering draws a via's cuts after the
solve (routing/lowering.py, `places`), and whether two fit (`fits`);
and the connections that cuts make, each between a piece of the
conductor below and one above, which the redundant cuts' check reads
(signoff/redundant_cuts/redundant_cuts.py) and the lowering makes room for
a second cut
at (`connections`; decisions/verification.md, "The redundant cuts hold
every connection to two cuts ..."; decisions/authored_routing.md,
"The lowering makes room for a second cut at every via ...").

A cut lies within one shape of the conductor below and one of the
conductor above, each enclosing it by its sides on two opposite sides and
by its ends on the other two, either way round, and keeps the layer's
space from every other cut along x or along y. A place across two shapes
of a conductor, or nearer another cut on a diagonal, as DRC's corner space
may allow, isn't measured. A place is a cut's bottom left corner, and a
range of places, (x0, y0, x1, y1), is closed, so it may be a line or a
point, as a rectangle can't."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.geometry import Rect

# The side of the squares of the index that finds shapes near a place, in
# nm: about a cut's pitch and a wire's width, so that a query reads few.
_BUCKET_NM = 2000


class Index:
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

    index = Index(rects)
    for i, r in enumerate(rects):
        if not nets[i]:
            continue
        for j in index.near(r):
            if j < i and nets[j] == nets[i] and r.touches(rects[j]):
                a, b = root(i), root(j)
                if a != b:
                    parent[max(a, b)] = min(a, b)
    return [root(i) for i in range(len(rects))]


def connections(
    cuts: Sequence[Rect],
    lows: Mapping[str, Sequence[tuple[Rect, str]]],
    highs: Sequence[tuple[Rect, str]],
) -> list[tuple[str, list[int]]]:
    """The connections that `cuts`, of one layer, make: each a piece of a
    conductor below, of `lows`' layers, and one of the conductor above,
    `highs`, each the shapes of one net, with its net, that touch
    (`pieces`), with the cuts between them, by index into `cuts`, as the
    redundant cuts' check reads them and the lowering finds the vias that
    make one alone; each with the layer below. A cut that lands on no
    conductor below or above is in none."""
    found: dict[tuple[str, int, int], list[int]] = defaultdict(list)
    above = _Pieces(highs)
    below = {layer: _Pieces(shapes) for layer, shapes in lows.items()}
    for i, cut in enumerate(cuts):
        high = above.piece_of(cut)
        if high is None:
            continue
        for layer, conductor in below.items():
            low = conductor.piece_of(cut)
            if low is not None:
                found[layer, low, high].append(i)
                break
    return [(layer, members) for (layer, _, _), members in found.items()]


class _Pieces:
    """A conductor's shapes, with their nets, and the pieces they make."""

    def __init__(self, shapes: Sequence[tuple[Rect, str]]) -> None:
        self.rects = [r for r, _ in shapes]
        self._of = pieces(self.rects, [net for _, net in shapes])
        self._index = Index(self.rects)

    def piece_of(self, cut: Rect) -> int | None:
        """The piece that holds `cut`: of a shape that overlaps it."""
        for i in self._index.near(cut):
            if self.rects[i].overlaps(cut):
                return self._of[i]
        return None


# A closed range of places, (x0, y0, x1, y1), in nm.
Range = tuple[int, int, int, int]

# A place: a cut's bottom left corner, (x, y), in nm.
Place = tuple[int, int]


@dataclass(frozen=True)
class Enclosures:
    """How far a cut's conductor below and its conductor above must enclose
    it: each on two opposite sides, and by its ends on the other two."""

    below: tuple[int, int]
    above: tuple[int, int]


def corners(r: Rect, enclosure: tuple[int, int], size: int) -> Iterator[Range]:
    """Where the bottom left corner of a cut `size` wide may be within `r`,
    by `enclosure`, its sides and its ends, either way round."""
    sides, ends = enclosure
    for ex, ey in sorted({(sides, ends), (ends, sides)}):
        x0, y0 = r.x0 + ex, r.y0 + ey
        x1, y1 = r.x1 - ex - size, r.y1 - ey - size
        if x0 <= x1 and y0 <= y1:
            yield x0, y0, x1, y1


def ranges(
    lows: Sequence[Rect], highs: Sequence[Rect], size: int, enclosures: Enclosures
) -> list[Range]:
    """Where a cut `size` wide may be within one of `lows`, shapes of the
    conductor below, and one of `highs`, of the conductor above, by their
    `enclosures`: a range for each pair of shapes that overlap, each way
    round, each once, in order, whatever order the shapes are in."""
    found: set[Range] = set()
    for low in lows:
        for high in highs:
            if not low.overlaps(high):
                continue
            for a in corners(low, enclosures.below, size):
                for b in corners(high, enclosures.above, size):
                    both = (
                        max(a[0], b[0]),
                        max(a[1], b[1]),
                        min(a[2], b[2]),
                        min(a[3], b[3]),
                    )
                    if both[0] <= both[2] and both[1] <= both[3]:
                        found.add(both)
    return sorted(found)


def free(places: Range, cuts: Sequence[Rect], size: int, space: int) -> list[Place]:
    """The places in `places` that put a cut `size` wide `space` from each
    of `cuts` along x or along y, at the extremes of where they may be:
    each cut rules out an open range of places, so the free places
    furthest apart, along x or along y, lie at an end of `places` or of a
    range that a cut rules out, both ways."""
    x0, y0, x1, y1 = places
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
        if clear((x, y), near, size, space)
    ]


def clear(place: Place, cuts: Sequence[Rect], size: int, space: int) -> bool:
    """Whether a cut `size` wide at `place` is `space` from each of `cuts`,
    along x or along y."""
    x, y = place
    return not any(
        c.x0 - space - size < x < c.x1 + space
        and c.y0 - space - size < y < c.y1 + space
        for c in cuts
    )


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
    found = [
        p
        for r in ranges(lows, highs, size, enclosures)
        for p in free(r, others, size, space)
    ]
    if not found:
        return False
    pitch = size + space
    xs = [x for x, _ in found]
    ys = [y for _, y in found]
    return max(xs) - min(xs) >= pitch or max(ys) - min(ys) >= pitch


def places(
    lows: Sequence[Rect],
    highs: Sequence[Rect],
    others: Sequence[Rect],
    size: int,
    space: int,
    enclosures: Enclosures,
    grid: int,
    origin: Rect,
    bounds: Range | None = None,
    array_space: int = 0,
    array_cuts: int = 0,
) -> list[Place]:
    """The places of as many cuts `size` wide as fit, as `fits` reads room
    for them, within `lows` and `highs` by their `enclosures`, with their
    corners within `bounds` where given, `space` apart and from each of
    `others`; `array_space` apart instead where they are an array of at
    least `array_cuts` both ways (GF180MCU's V*.2b), and on the `grid`, on
    which every shape, cut, bound and size must stand, as a layout's do.
    `origin` is the single cut that they replace. Two places or more
    exactly where `fits` finds room for two, and none elsewhere, the single
    cut staying, so that the lowering leaves no single cut that the
    redundant cuts' check finds room beside, on the shapes that both see.

    The more of two ways, the first where they tie: the largest array that
    fits in one range, centred in it, as `primitives.cuts` centres an array
    in a region, half a grid step towards `origin`'s centre where the slack
    is an odd number of steps, less those that another cut stands too near;
    and cuts placed one at a time from `origin` outward, each at the free
    place that ranks first, across the ranges. Of the ranges' arrays, the
    largest, then the one that ranks first (`_ranking`: its distances to
    `origin` and to the ranges' middle, then to each other cut and to each
    corner of the shapes, sorted), then the one of the largest range, then
    the one most centred in its range. Where neither way gives two, the two
    free places furthest apart, along x, or along y where they don't spread
    a pitch along x, which `fits` finds wherever it finds room for two.

    The places don't depend on the order of the shapes or the other cuts.
    They are found in a frame of `origin`'s, whichever of the four, its own
    or its mirror images about its centre's vertical, its horizontal or
    both, sees the least serialisation of the shapes, the other cuts and
    `bounds`, which a mirror image's frame sees too, and are mapped back;
    ties that nothing a mirror keeps breaks, as between places that are
    images under a symmetry of the configuration about its diagonal or a
    quarter turn, go by the bottom left of that frame. So mirror images of
    the shapes, `others`, `bounds` and `origin`, about x or about y or
    both, give mirror images of the places, but for one exception. A
    configuration that is its own mirror image, about one of those lines
    or `origin`'s centre, takes a fill that is its own mirror image too, of
    two cuts or more (`_symmetric`), where one fits on the grid: all of the
    centred array of a range symmetric about `origin`, its slack even, or
    cuts placed a place and its images at a time, in pairs about an axis
    at half a grid step. Where none fits, as where the axis would cut each
    cut of a row across two shapes, it takes one that is its own image
    under one of its mirror images where one fits, else the frame's own:
    then two fit, as `fits` finds, but the places aren't their own mirror
    image, and a mirror image of the configuration may take the image of
    another fill, up to a pitch from it."""
    for r in [*lows, *highs, *others, origin]:
        if any(v % grid for v in (r.x0, r.y0, r.x1, r.y1)):
            raise ValueError(f"{r} is off the {grid} nm grid")
    if size % grid or (bounds is not None and any(v % grid for v in bounds)):
        raise ValueError(f"the cut or its bounds are off the {grid} nm grid")
    flip, keeping = _frame(lows, highs, others, size, origin, bounds)
    frame_lows = [flip.rect(r) for r in lows]
    frame_highs = [flip.rect(r) for r in highs]
    frame_others = [flip.rect(r) for r in others]
    frame_bounds = flip.range(bounds) if bounds is not None else None
    found = _placed(
        frame_lows,
        frame_highs,
        frame_others,
        size,
        space,
        enclosures,
        grid,
        origin,
        frame_bounds,
        array_space,
        array_cuts,
    )
    if keeping:
        found = _symmetric(
            found,
            _within(frame_lows, frame_highs, size, enclosures, frame_bounds),
            _ranking(
                origin,
                _within(frame_lows, frame_highs, size, enclosures, frame_bounds),
                size,
                [*frame_lows, *frame_highs],
                frame_others,
            ),
            frame_others,
            size,
            space,
            grid,
            keeping,
            array_space,
            array_cuts,
        )
    return sorted(flip.place(p) for p in found)


def _within(
    lows: Sequence[Rect],
    highs: Sequence[Rect],
    size: int,
    enclosures: Enclosures,
    bounds: Range | None,
) -> list[Range]:
    """The ranges of places within `lows` and `highs`, cut to `bounds`."""
    found = ranges(lows, highs, size, enclosures)
    if bounds is None:
        return found
    return [
        r
        for r in (
            (
                max(r[0], bounds[0]),
                max(r[1], bounds[1]),
                min(r[2], bounds[2]),
                min(r[3], bounds[3]),
            )
            for r in found
        )
        if r[0] <= r[2] and r[1] <= r[3]
    ]


def _symmetric(
    found: list[Place],
    within: Sequence[Range],
    rank: _Rank,
    others: Sequence[Rect],
    size: int,
    space: int,
    grid: int,
    keeping: Sequence[_Flip],
    array_space: int,
    array_cuts: int,
) -> list[Place]:
    """Of a configuration that is its own mirror image under `keeping`,
    the places `found` where they are their own images too; else a fill
    that is, of two cuts or more, where one fits: the more of those of
    `found` whose images are places too and of cuts placed a mirror
    image's set at a time (`_paired`), the first where they tie. Where
    none fits under all of `keeping`, as where the axis would cut each cut
    of a row across two shapes, a fill that is its own image under one of
    them, the first of the mirror images about the vertical, the
    horizontal and both that has one; and `found` only where none of them
    has a fill of two."""
    have = set(found)
    groups = [list(keeping)] + ([[k] for k in keeping] if len(keeping) > 1 else [])
    for group in groups:
        if all(k.place(p) in have for p in found for k in group):
            return found
        kept = [p for p in found if all(k.place(p) in have for k in group)]
        paired = _paired(within, others, size, space, grid, rank, group)
        if array_space and is_array(paired, array_cuts):
            paired = _paired(within, others, size, array_space, grid, rank, group)
        best = paired if len(paired) > len(kept) else kept
        if len(best) >= 2:
            return best
    return found


def _paired(
    within: Sequence[Range],
    others: Sequence[Rect],
    size: int,
    space: int,
    grid: int,
    rank: _Rank,
    keeping: Sequence[_Flip],
) -> list[Place]:
    """Cuts placed in the ranges `within`, a place and its images under
    `keeping` at a time, each set at the free place that ranks first
    (`_ranking`) of those whose images are places `space` apart, or the
    place itself: so the places are their own mirror images. The places
    tried are the free places at the ranges' extremes, and those moved
    onto each axis of `keeping`, where a cut can stand on it, and to the
    nearest place a pitch from its image across it, as a pair about an
    axis at half a grid step must stand."""
    pitch = size + space
    taken: list[Rect] = []
    chosen: set[Place] = set()

    def snapped(v: int) -> int:
        return v // grid * grid

    def axis(doubled: int) -> set[int]:
        """Where a cut's corner stands on an axis, twice its coordinate,
        where it can, and where a pair's stand nearest it."""
        at = {(doubled - size) // 2} if (doubled - size) % (2 * grid) == 0 else set()
        pair = snapped((doubled - size - pitch) // 2)
        return at | {pair, doubled - size - pair}

    xs = set().union(*(axis(k.x) for k in keeping if k.x is not None))
    ys = set().union(*(axis(k.y) for k in keeping if k.y is not None))

    def images(p: Place) -> list[Place]:
        return sorted({p, *(k.place(p) for k in keeping)})

    def placeable(p: Place) -> bool:
        group = images(p)
        return all(
            any(r[0] <= q[0] <= r[2] and r[1] <= q[1] <= r[3] for r in within)
            and clear(q, [*others, *taken], size, space)
            and clear(
                q,
                [Rect(o[0], o[1], o[0] + size, o[1] + size) for o in group if o != q],
                size,
                space,
            )
            for q in group
        )

    while True:
        free_places = _candidates(within, [*others, *taken], size, space)
        tried = {(x, y) for p in free_places for x in {p[0], *xs} for y in {p[1], *ys}}
        candidates = [p for p in sorted(tried) if placeable(p)]
        if not candidates:
            break
        p = min(
            candidates, key=lambda p: (*rank((2 * p[0] + size, 2 * p[1] + size)), p)
        )
        for q in images(p):
            chosen.add(q)
            taken.append(Rect(q[0], q[1], q[0] + size, q[1] + size))
    return sorted(chosen)


@dataclass(frozen=True)
class _Flip:
    """A mirror image about the vertical, the horizontal or both through a
    point, each twice its coordinate, or none, as `None`; of a rectangle,
    of a cut's corner and of a range of corners of cuts `size` wide."""

    x: int | None
    y: int | None
    size: int

    def rect(self, r: Rect) -> Rect:
        x0, x1 = (self.x - r.x1, self.x - r.x0) if self.x is not None else (r.x0, r.x1)
        y0, y1 = (self.y - r.y1, self.y - r.y0) if self.y is not None else (r.y0, r.y1)
        return Rect(x0, y0, x1, y1)

    def place(self, p: Place) -> Place:
        return (
            self.x - p[0] - self.size if self.x is not None else p[0],
            self.y - p[1] - self.size if self.y is not None else p[1],
        )

    def range(self, r: Range) -> Range:
        x0, y0 = self.place((r[0], r[1]))
        x1, y1 = self.place((r[2], r[3]))
        return min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1)


# How a frame sees the shapes below, the shapes above and the other cuts,
# each relative to the single cut's centre, doubled, and the bounds.
_Seen = tuple[
    tuple[tuple[int, int, int, int], ...],
    tuple[tuple[int, int, int, int], ...],
    tuple[tuple[int, int, int, int], ...],
    tuple[int, ...],
]


def _frame(
    lows: Sequence[Rect],
    highs: Sequence[Rect],
    others: Sequence[Rect],
    size: int,
    origin: Rect,
    bounds: Range | None,
) -> tuple[_Flip, list[_Flip]]:
    """Of `origin`'s frame and its mirror images about its centre's
    vertical, horizontal and both, the one that sees the least
    serialisation of the shapes, the other cuts and `bounds`, each
    relative to `origin`'s centre, sorted, the first of those that tie: a
    configuration and its mirror image choose frames in which they are one
    configuration. And the mirror images that the configuration is its own
    image under, which see what its own frame does."""
    cx, cy = origin.x0 + origin.x1, origin.y0 + origin.y1

    def seen(flip: _Flip) -> _Seen:
        def relative(r: Rect) -> tuple[int, int, int, int]:
            m = flip.rect(r)
            return 2 * m.x0 - cx, 2 * m.y0 - cy, 2 * m.x1 - cx, 2 * m.y1 - cy

        b = flip.range(bounds) if bounds is not None else None
        return (
            tuple(sorted(relative(r) for r in lows)),
            tuple(sorted(relative(r) for r in highs)),
            tuple(sorted(relative(r) for r in others)),
            (2 * b[0] - cx, 2 * b[1] - cy, 2 * b[2] - cx, 2 * b[3] - cy)
            if b is not None
            else (),
        )

    flips = [
        _Flip(None, None, size),
        _Flip(cx, None, size),
        _Flip(None, cy, size),
        _Flip(cx, cy, size),
    ]
    seeing = [seen(f) for f in flips]
    least = min(seeing)
    frame = flips[seeing.index(least)]
    return frame, [f for f, v in zip(flips[1:], seeing[1:]) if v == seeing[0]]


def _placed(
    lows: Sequence[Rect],
    highs: Sequence[Rect],
    others: Sequence[Rect],
    size: int,
    space: int,
    enclosures: Enclosures,
    grid: int,
    origin: Rect,
    bounds: Range | None,
    array_space: int,
    array_cuts: int,
) -> list[Place]:
    """`places` in the frame that it chose, before the choice of a fill
    that is its own mirror image."""
    found = _within(lows, highs, size, enclosures, bounds)
    rank = _ranking(origin, found, size, [*lows, *highs], others)
    best: list[Place] = []
    best_key: tuple[object, ...] | None = None
    for r in found:
        filled = [
            p
            for p in _centred(r, size, space, grid, origin, array_space, array_cuts)
            if clear(p, others, size, space)
        ]
        if not filled:
            continue
        centre = _centre(filled, size)
        # Of arrays as large, the one that ranks first, then from the
        # largest range, then the most centred in it, all of which a mirror
        # image keeps, so that it picks the image of the same range; and
        # only where all of those tie, the bottom left.
        key = (
            -len(filled),
            *rank(centre),
            -(r[2] - r[0] + 1) * (r[3] - r[1] + 1),
            _squared(centre, (r[0] + r[2] + size, r[1] + r[3] + size)),
            sorted(filled),
        )
        if best_key is None or key < best_key:
            best, best_key = filled, key
    outward = _outward(found, others, size, space, rank)
    if array_space and is_array(outward, array_cuts):
        outward = _outward(found, others, size, array_space, rank)
    if len(outward) > len(best):
        best = outward
    if len(best) >= 2:
        return best
    return _furthest(found, others, size, space, origin, rank)


_Rank = Callable[[tuple[int, int]], tuple[int, int, tuple[int, ...], tuple[int, ...]]]


def _ranking(
    origin: Rect,
    found: Sequence[Range],
    size: int,
    shapes: Sequence[Rect],
    others: Sequence[Rect],
) -> _Rank:
    """How a doubled point ranks, by squares of distances, smaller first:
    its distance to `origin`'s centre, then to the middle of the cuts that
    the ranges `found` hold, then its distances to the centres of the
    `others`, sorted, then those to the corners of the `shapes`, sorted.
    A mirror image of the shapes, the other cuts and `origin` keeps each
    of them, so two places tie only where they stand as far from `origin`
    and from the ranges' middle and see one multiset of distances to the
    other cuts and one to the shapes' corners, as two places that are each
    other's image under a symmetry of the configuration do, about its
    diagonal or turned a quarter; only those go by the bottom left of the
    frame that `places` chose, which a mirror image chooses too."""
    centre = (origin.x0 + origin.x1, origin.y0 + origin.y1)
    middle = _middle(found, size)
    near = [(o.x0 + o.x1, o.y0 + o.y1) for o in others]
    corners = sorted(
        {(2 * x, 2 * y) for r in shapes for x in (r.x0, r.x1) for y in (r.y0, r.y1)}
    )

    def rank(
        point: tuple[int, int],
    ) -> tuple[int, int, tuple[int, ...], tuple[int, ...]]:
        return (
            _squared(point, centre),
            _squared(point, middle),
            tuple(sorted(_squared(point, o) for o in near)),
            tuple(sorted(_squared(point, c) for c in corners)),
        )

    return rank


def _centre(places: Sequence[Place], size: int) -> tuple[int, int]:
    """Twice the centre of the cuts `size` wide at `places`, in nm, so that
    it is a whole number."""
    xs = [x for x, _ in places]
    ys = [y for _, y in places]
    return min(xs) + max(xs) + size, min(ys) + max(ys) + size


def _squared(a: tuple[int, int], b: tuple[int, int]) -> int:
    """The square of the distance between two points."""
    return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2


def _middle(found: Sequence[Range], size: int) -> tuple[int, int]:
    """Twice the middle of the cuts `size` wide that the ranges `found`
    hold, in nm."""
    if not found:
        return 0, 0
    return (
        min(r[0] for r in found) + max(r[2] for r in found) + size,
        min(r[1] for r in found) + max(r[3] for r in found) + size,
    )


def _centred(
    r: Range,
    size: int,
    space: int,
    grid: int,
    origin: Rect,
    array_space: int,
    array_cuts: int,
) -> list[Place]:
    """The places of the largest array of cuts `size` wide whose corners
    are in `r`, centred in it, on the `grid`: where its slack is an odd
    number of grid steps, half a step towards `origin`'s centre, or
    towards the bottom left where `origin` is at the range's centre."""
    x0, y0, x1, y1 = r
    pitch = size + space
    columns, rows = (x1 - x0) // pitch + 1, (y1 - y0) // pitch + 1
    if array_space and min(columns, rows) >= array_cuts:
        pitch = size + array_space
        columns, rows = (x1 - x0) // pitch + 1, (y1 - y0) // pitch + 1

    def start(low: int, high: int, count: int, towards: int) -> int:
        steps = (high - low - (count - 1) * pitch) // grid
        half = steps // 2
        # Up where `towards`, doubled, is past the range's centre, doubled.
        if steps % 2 and towards > low + high + size:
            half += 1
        return low + half * grid

    left = start(x0, x1, columns, origin.x0 + origin.x1)
    bottom = start(y0, y1, rows, origin.y0 + origin.y1)
    return [
        (left + i * pitch, bottom + j * pitch)
        for j in range(rows)
        for i in range(columns)
    ]


def _candidates(
    found: Sequence[Range], cuts: Sequence[Rect], size: int, space: int
) -> list[Place]:
    """The free places at the extremes of the ranges `found`, each once."""
    return sorted({p for r in found for p in free(r, cuts, size, space)})


def _outward(
    found: Sequence[Range],
    others: Sequence[Rect],
    size: int,
    space: int,
    rank: _Rank,
) -> list[Place]:
    """Cuts placed one at a time in the ranges `found`, from the single cut
    outward: each at the free place that ranks first (`_ranking`), the
    nearest the single cut, then the bottom left."""
    taken: list[Rect] = []
    chosen: list[Place] = []

    def key(p: Place) -> tuple[object, ...]:
        return (*rank((2 * p[0] + size, 2 * p[1] + size)), p)

    candidates = _candidates(found, others, size, space)
    while candidates:
        x, y = min(candidates, key=key)
        chosen.append((x, y))
        taken.append(Rect(x, y, x + size, y + size))
        candidates = _candidates(found, [*others, *taken], size, space)
    return chosen


def _furthest(
    found: Sequence[Range],
    others: Sequence[Rect],
    size: int,
    space: int,
    origin: Rect,
    rank: _Rank,
) -> list[Place]:
    """The two free places of the ranges `found` furthest apart along x, a
    pitch or more, else along y; of several at one extreme, the one nearest
    `origin` across, then the one that ranks first (`_ranking`), then the
    bottom left. None where no two are a pitch apart."""
    candidates = _candidates(found, others, size, space)
    if not candidates:
        return []
    pitch = size + space
    for axis in (0, 1):
        low = min(p[axis] for p in candidates)
        high = max(p[axis] for p in candidates)
        if high - low < pitch:
            continue
        across = 1 - axis
        at = (origin.x0, origin.y0)[across]

        def nearest(value: int) -> Place:
            return min(
                (p for p in candidates if p[axis] == value),
                key=lambda p: (
                    abs(p[across] - at),
                    *rank((2 * p[0] + size, 2 * p[1] + size)),
                    p,
                ),
            )

        return [nearest(low), nearest(high)]
    return []


def is_array(places: Sequence[Place], cuts: int) -> bool:
    """Whether `places` stand in at least `cuts` columns and `cuts` rows.
    Only the places count: another cut near enough to join their array,
    which GF180MCU's V*.2b counts too, doesn't: DRC holds that, and no
    layout reaches it, as a contact's via fills one row along its head."""
    return (
        cuts > 0
        and len({x for x, _ in places}) >= cuts
        and len({y for _, y in places}) >= cuts
    )
