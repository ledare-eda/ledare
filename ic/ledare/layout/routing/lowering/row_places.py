"""The native rows' and frames' places in the solve: what moves with each
row and frame, the relations of their gaps in the discovery problem and
after it, frames side by side, the steps of the rows' latch-up limits,
and what moves with the rows that the lowering's caller placed again where
the solve put them."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from functools import partial
from itertools import pairwise

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import Graph, Pin
from ic.ledare.layout.routing.lowering.constraints import (
    Constraints,
    Difference,
    in_64_bits,
)
from ic.ledare.layout.routing.lowering.least_gaps import _gap_held, held_alike
from ic.ledare.layout.routing.lowering.placing import um
from ic.ledare.layout.routing.lowering.rows import Frame, Object, Row, Rows
from ic.ledare.layout.rows.facing import Facing, facing
from ic.ledare.layout.rows.placed import AtLeast, Reach, Stepped
from ic.ledare.layout.spacing import layer_space, obstacles_of
from ic.ledare.layout.tech import Tech


def anchored(
    placed: Rows | None,
    graph: Graph,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object],
) -> tuple[
    dict[str, int], dict[str, str], dict[str, str], dict[str, str], dict[str, str]
]:
    """What moves with each of the ``placed`` native rows: the variable of
    each row's offset ($row.<name>) with the offset, which the solve pins
    it at, and where frames stand side by side, of each frame's across
    ($frame.<name>) with its; the variable of the row of each of the
    graph's pins, by its node, and of each object, by name (``_row_of``);
    and the variable of the frame of each, where frames stand side by side.
    Others stay where they are."""
    if placed is None:
        return {}, {}, {}, {}, {}
    rows_at = {"$row." + r.name: r.offset for r in placed.rows}
    rows_at |= {"$frame." + f.name: f.offset for f in placed.frames}
    frame_of = _frame_of(placed)
    windows = {name: shape.rect for name, shape in placed.pins.items()}
    pin_rows: dict[str, str] = {}
    pin_frames: dict[str, str] = {}
    for n in graph.nodes:
        if isinstance(n, Pin) and n.source in pins:
            row = _row_of(placed, n.source, pins[n.source].rect, windows)
            if row is not None:
                pin_rows[n.name] = "$row." + row
                if row in frame_of:
                    pin_frames[n.name] = frame_of[row]
    object_rows: dict[str, str] = {}
    object_frames: dict[str, str] = {}
    bounds = {name: o.rect for name, o in placed.objects.items()}
    for name, o in objects.items():
        row = _row_of(placed, name, o.rect, bounds)
        if row is not None:
            object_rows[name] = "$row." + row
            if row in frame_of:
                object_frames[name] = frame_of[row]
    return rows_at, pin_rows, object_rows, pin_frames, object_frames


def _frame_of(placed: Rows) -> dict[str, str]:
    """The variable of each row's frame's offset across ($frame.<name>), by
    the row's name, where frames stand side by side; else none."""
    return {r.name: "$frame." + r.frame for r in placed.rows if placed.frames}


def shape_frames(placed: Rows | None) -> dict[Shape, str]:
    """The variable of the frame of each of the rows' shapes, where frames
    stand side by side."""
    if placed is None or not placed.frames:
        return {}
    frame_of = _frame_of(placed)
    return {s: frame_of[r] for s, r in placed.owners.items()}


def _row_of(placed: Rows, name: str, rect: Rect, own: Mapping[str, Rect]) -> str | None:
    """The row that a pin's window or an object's bound moves with:
    ``placed``'s own, as placed there (``own``, by name); or a window or a
    bound of the routing's own that lies within one row's envelope across
    the rows, and where frames stand side by side, across them too."""
    if own.get(name) == rect and name in placed.anchors:
        return placed.anchors[name]
    within = [
        r.name
        for r in placed.rows
        if r.envelope.y0 <= rect.y0
        and rect.y1 <= r.envelope.y1
        and (
            not placed.frames or (r.envelope.x0 <= rect.x0 and rect.x1 <= r.envelope.x1)
        )
    ]
    return within[0] if len(within) == 1 else None


def _moved(
    placed: Rows,
    moved: Rows,
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object],
) -> tuple[dict[str, Shape], dict[str, Object]]:
    """``pins`` and ``objects`` where the rows ``placed`` stand ``moved``:
    each that moves with a row (``_row_of``) by as much as the row, and
    across by as much as its frame; refused where it moves past the 64 bits
    in which a shape holds its rectangle, a value derived from the request
    that the lowering doesn't take (decisions/authored_routing.md, "The
    lowering's requests and its results ... are messages ...")."""
    across = {
        f.name: m.offset - f.offset
        for f, m in zip(placed.frames, moved.frames, strict=True)
    }
    by = {
        r.name: (across.get(r.frame, 0), m.offset - r.offset)
        for r, m in zip(placed.rows, moved.rows, strict=True)
    }

    def held(rect: Rect, by: tuple[int, int], what: str) -> Rect:
        # ``rect`` moved ``by``, refused past 64 bits.
        moved = rect.moved(*by)
        if not all(in_64_bits(v) for v in (moved.x0, moved.y0, moved.x1, moved.y1)):
            raise LayoutError(
                f"{what}: moved with its row to {moved}, past the 64 bits in which "
                "a shape holds its rectangle"
            )
        return moved

    windows = {name: shape.rect for name, shape in placed.pins.items()}
    new_pins: dict[str, Shape] = {}
    for name, shape in pins.items():
        row = _row_of(placed, name, shape.rect, windows)
        dx, dy = by[row] if row is not None else (0, 0)
        new_pins[name] = replace(shape, rect=held(shape.rect, (dx, dy), f"pin {name}"))
    new_objects: dict[str, Object] = {}
    bounds = {name: o.rect for name, o in placed.objects.items()}
    for name, o in objects.items():
        row = _row_of(placed, name, o.rect, bounds)
        dx, dy = by[row] if row is not None else (0, 0)
        new_objects[name] = replace(o, rect=held(o.rect, (dx, dy), f"object {name}"))
    return new_pins, new_objects


def moves[K](
    moved: Mapping[str, int], frames: Mapping[K, str], rows: Mapping[K, str]
) -> Callable[[K], tuple[int, int]]:
    """How far what stands on the rows moves, by its key, where the
    single-cut pass moves the rows and the frames by ``moved``, by their
    variables: across with its frame (``frames``), up with its row
    (``rows``)."""
    return lambda key: (
        moved.get(frames.get(key, ""), 0),
        moved.get(rows.get(key, ""), 0),
    )


def _frame_rows(
    constraints: Constraints,
    placed: Rows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations of frames side by side in the discovery problem, whose
    rows' and frames' offsets the one solve places (decisions/
    authored_routing.md, "Frames side by side are placed in the one solve,
    ..."): each frame's rows as a stack's (`_gap_rows`); each frame's
    aligned row (`Rows.aligned`) level with the first frame's, as
    placed, so that placing the frames again puts every row where the solve
    put it; and each two neighbouring frames' envelopes at least 0 apart."""
    _gap_rows(constraints, placed, names, alike)
    rows = placed.rows
    first, *others = placed.aligned
    for k in others:
        apart = rows[k].offset - rows[first].offset
        why = (
            f"frame {rows[k].frame}'s {rows[k].name} aligned with "
            f"frame {rows[first].frame}'s {rows[first].name}"
        )
        constraints.add(names[first], names[k], apart, why)
        constraints.add(names[k], names[first], -apart, why)
    for a, b in pairwise(placed.frames):
        constraints.add(
            "$frame." + a.name,
            "$frame." + b.name,
            (a.envelope.x1 - a.offset) - (b.envelope.x0 - b.offset),
            f"frame {b.name} right of frame {a.name}",
        )


def _frames_later(
    constraints: Constraints,
    tech: Tech,
    placed: Rows,
    names: Sequence[str],
    big: int,
    dry: bool,
) -> None:
    """What joins the solve of frames side by side after the discovery: the
    statements' bounds on the gaps (`_stated_gaps`, `_between_frames`), but
    in the single-cut pass (``dry``); the rules between the frames' shapes
    (`_frames_apart`); and the rows' latch-up steps (`_stepped_limits`)."""
    _stated_gaps(constraints, placed, names, dry)
    pinned = {} if dry else _between_frames(constraints, placed)
    _frames_apart(constraints, tech, placed, big, pinned)
    _stepped_limits(constraints, placed, big)


def _between_frames(constraints: Constraints, placed: Rows) -> dict[int, int]:
    """Each gap between the frames at least its stated least, between their
    envelopes, the frames' offsets across their variables ($frame.<name>);
    and of the gaps that the layout pins, by the later frame's place, the
    least distance between the frames' offsets that the stated gap asks,
    which `_frames_apart` holds as the larger of it and what the rules
    ask: on the grid, rounded up once, as placement snaps a frame's offset
    up, so that the two bounds are one distance."""
    frames = placed.frames
    pinned: dict[int, int] = {}
    for k, ((a, b), gap, loose) in enumerate(
        zip(pairwise(frames), placed.frame_gaps, placed.frames_free, strict=True)
    ):
        least = gap.nm if isinstance(gap, AtLeast) else gap
        distance = (a.envelope.x1 - a.offset) - (b.envelope.x0 - b.offset) + least
        distance = -(-distance // constraints.grid) * constraints.grid
        constraints.add(
            "$frame." + a.name,
            "$frame." + b.name,
            distance,
            f"frame {b.name} at least {um(least)} um right of frame {a.name}",
        )
        if not loose:
            pinned[k + 1] = distance
    return pinned


def _frames_apart(
    constraints: Constraints,
    tech: Tech,
    placed: Rows,
    big: int,
    pinned: Mapping[int, int],
) -> None:
    """Each two shapes of two frames that placement's rules keep apart
    (`facing`), apart across, the later frame right of the earlier by what
    they ask, or up and down, the later's above the earlier's or below it,
    or, a top plate's projection, enclosed by the metal: a choice
    of the solve's, its options that the differences rule out dropped, a
    pair with one left a row; only those whose need across exceeds the
    least that the differences let the frames stand apart. Each gap
    between frames that the layout pins (``pinned``) is the larger of the
    stated gap and the required gap (decisions/authored_routing.md, "Frames
    side by side are placed in the one solve, ..."): no wider than the
    stated gap, or than what a pair of the later frame and any earlier one
    that faces asks, a choice too (`_facing_at`)."""
    frames = placed.frames
    views = [
        replace(
            placed,
            rows=tuple(r for r in placed.rows if r.frame == f.name),
            shapes=f.shapes,
        )
        for f in frames
    ]
    widest: dict[int, list[list[Difference]]] = {k: [] for k in pinned}
    grid = constraints.grid
    n = 0
    for k in range(1, len(frames)):
        for i in range(k):
            a, b = "$frame." + frames[i].name, "$frame." + frames[k].name
            shift = frames[k].offset - frames[i].offset
            low, _ = constraints.between(a, b)
            nearer = (low if low is not None else -big) - shift
            why = (
                f"frames {frames[i].name} and {frames[k].name}: their shapes "
                "apart by the rules between them"
            )
            if not in_64_bits(nearer):
                # The rules take a distance in 64 bits: refused before
                # they take it.
                raise LayoutError(
                    f"{why}: {nearer} nm nearer than placed, past the 64 bits "
                    "in which the rules take a distance"
                )
            for frame, view in ((frames[k], views[k]), (frames[i], views[i])):
                _readable(view, frame.name, why)
            _within_reach(tech, views[i], views[k], nearer, why)
            for f in facing(tech, [views[i]], views[k], nearer):
                across = -(-(f.need + shift) // grid) * grid
                options = _sides_apart(f, a, b, shift, across, why)
                kept = [options[0]] + [
                    o
                    for o in options[1:]
                    if all(
                        (high := constraints.between(u, v)[1]) is None or high >= d
                        for u, v, d, _, _ in o
                    )
                ]
                if len(kept) == 1:
                    for difference in kept[0]:
                        constraints.add(*difference)
                else:
                    constraints.one_of(f"frames.{n}", kept, why, (), big)
                    n += 1
                if k in widest:
                    widest[k].append(_facing_at(f, a, b, across, grid, why))
    for k, distance in pinned.items():
        a, b = "$frame." + frames[k - 1].name, "$frame." + frames[k].name
        why = (
            f"frame {frames[k].name} as stated from frame {frames[k - 1].name}, "
            "or as the rules between their shapes ask"
        )
        options = [[(b, a, -distance, why, ())], *widest[k]]
        if len(options) == 1:
            constraints.add(*options[0][0])
        else:
            constraints.one_of(f"frames.pinned.{k}", options, why, (), big)


def _readable(view: Rows, frame: str, why: str) -> None:
    """Refuse a shape of ``view``, frame ``frame``'s rows and shapes, that
    `facing` can't read, as it reads them, shape by shape: one owned by a
    row that isn't the frame's, one of no row with no edges, one whose
    edges `facing` would compute past the 64 bits in which the rules' `_core`
    takes them, and one whose edges leave it empty where the rows stand;
    then a row that keeps a clearance whose envelope `facing` would read
    from its offset past 64 bits: each a request's rows that the decoding
    takes (decisions/authored_routing.md, "The lowering's requests and its
    results ... are messages ..."). A shape's edges are each a row, the last
    of its name, and how far above its offset; a row that the frame doesn't
    hold stands at 0. A shape that a row owns stands from its row's offset,
    the first row of that name's, as `facing` reads it."""
    names = {r.name for r in view.rows}
    offsets = {r.name: r.offset for r in view.rows}
    beyond = "past the 64 bits in which the rules take a coordinate"
    for j, s in enumerate(view.shapes):
        shape = f"{why}: frame {frame}'s shape {j}, on {s.layer},"
        owner = view.owners.get(s)
        if owner is not None:
            if owner not in names:
                raise LayoutError(f"{shape} is of row {owner}, which isn't the frame's")
            own = next(r.offset for r in view.rows if r.name == owner)
            for edge in (s.rect.y0 - own, s.rect.y1 - own):
                if not in_64_bits(edge):
                    raise LayoutError(
                        f"{shape} has an edge {edge} nm above its row, {beyond}"
                    )
            edges = ((owner, s.rect.y0 - own), (owner, s.rect.y1 - own))
        else:
            found = view.edges.get(s)
            if found is None:
                raise LayoutError(f"{shape} is of no row and has no edges")
            edges = found
        (low, bottom), (high, top) = edges
        for at in (offsets.get(low, 0) + bottom, offsets.get(high, 0) + top):
            if not in_64_bits(at):
                raise LayoutError(
                    f"{shape} has an edge at {at} nm where the rows stand, {beyond}"
                )
        if owner is None and offsets.get(low, 0) + bottom >= offsets.get(high, 0) + top:
            raise LayoutError(
                f"{shape} is empty between its edges where the rows stand"
            )
    for r in view.rows:
        if not r.clearance:
            continue
        for edge in (r.envelope.y0 - r.offset, r.envelope.y1 - r.offset):
            if not in_64_bits(edge):
                raise LayoutError(
                    f"{why}: frame {frame}'s row {r.name}'s envelope has an edge {edge} nm "
                    f"above its offset, {beyond}"
                )


def _within_reach(tech: Tech, left: Rows, right: Rows, nearer: int, why: str) -> None:
    """Refuse two frames side by side, ``left`` and ``right``, the earlier
    and the later frame's rows and shapes, whose sums across `facing` could
    take past the 64 bits in which the rules' `_core` takes them, before it
    takes them, a request's rows that the decoding takes
    (decisions/authored_routing.md, "The lowering's requests and its
    results ... are messages ..."): a bound that covers each of them, from
    the frames' extremes, rather than `facing`'s own pairs, which it would
    copy. Each sum is a right side of the earlier frame's, of a shape or of
    the envelope of a row that keeps a clearance, widened by a space that
    `facing` adds (the rules' between the two frames' layers, a shape's own
    as placement keeps it, a row's clearance) or narrowed by a clearance
    below 0, less a left side of the later frame's, or less ``nearer``. A
    rule's failure is the one that `facing` would raise, which reads every
    figure that this does."""
    lefts = [s.rect.x1 for s in left.shapes]
    lefts += [r.envelope.x1 for r in left.rows if r.clearance]
    rights = [s.rect.x0 for s in right.shapes]
    rights += [r.envelope.x0 for r in right.rows if r.clearance]
    if not lefts or not rights:
        return
    spaces = [o.space for o in obstacles_of(tech, left.shapes)]
    spaces += [o.space for o in obstacles_of(tech, right.shapes)]
    spaces += [
        layer_space(tech, a, b)
        for a in sorted({s.layer for s in left.shapes})
        for b in sorted({s.layer for s in right.shapes})
    ]
    clearances = [r.clearance for view in (left, right) for r in view.rows]
    widest = max([0, *spaces, *clearances])
    narrowest = min([0, *clearances])
    high, low = max(lefts) + widest, min(lefts) + narrowest
    for value in (
        high,
        low,
        high - min(min(rights), nearer),
        low - max(max(rights), nearer),
    ):
        if not in_64_bits(value):
            raise LayoutError(
                f"{why}: {value} nm across, as far as the rules between their shapes "
                "reach, past the 64 bits in which the rules take a distance"
            )


def _sides_apart(
    f: Facing, a: str, b: str, shift: int, across: int, why: str
) -> list[list[Difference]]:
    """The ways that ``f``'s two shapes keep apart, each the differences
    that it holds between the frames' offsets across (``a``, ``b``, ``b``'s
    frame ``shift`` right of ``a``'s as placed) and the rows' offsets that
    the shapes' edges move with (`Facing`): across, the later right of the
    earlier by ``across``, on the grid; the later's shape above the
    earlier's, or below it; and a top plate's projection enclosed by the
    metal."""
    (a_low, a_bottom), (a_high, a_top) = f.left_edges
    (b_low, b_bottom), (b_high, b_top) = f.right_edges

    def rows(lower: str, upper: str, distance: int) -> Difference:
        # The row ``upper`` at least ``distance`` above the row ``lower``.
        return ("$row." + lower, "$row." + upper, distance, why, ())

    space = f.space
    above = [rows(a_high, b_low, a_top + space - b_bottom)]
    below = [rows(b_high, a_low, b_top + space - a_bottom)]
    if not f.plate:
        return [[(a, b, across, why, ())], above, below]
    l, r = f.left, f.right
    if f.plate == "left":
        enclosed = [
            (b, a, r.x0 - l.x0 - shift, why, ()),
            (a, b, l.x1 - r.x1 + shift, why, ()),
            rows(b_low, a_low, b_bottom - a_bottom),
            rows(a_high, b_high, a_top - b_top),
        ]
    else:
        enclosed = [
            (a, b, l.x0 - r.x0 + shift, why, ()),
            (b, a, r.x1 - l.x1 - shift, why, ()),
            rows(a_low, b_low, a_bottom - b_bottom),
            rows(b_high, a_high, b_top - a_top),
        ]
    return [[(a, b, across, why, ())], above, below, enclosed]


def _facing_at(
    f: Facing, a: str, b: str, across: int, grid: int, why: str
) -> list[Difference]:
    """Where ``f``'s two shapes face each other, nearer than their space
    across y, and the later frame stands no further right of the earlier
    than they ask (``across``, as `_sides_apart` holds it): a pinned gap's
    width that the rules set. Each strict bound is the least on the grid
    above what it exceeds."""
    (a_low, a_bottom), (a_high, a_top) = f.left_edges
    (b_low, b_bottom), (b_high, b_top) = f.right_edges
    space = f.space

    def above(d: int) -> int:
        return (d // grid + 1) * grid

    return [
        (b, a, -across, why, ()),
        # The later's bottom below the earlier's top plus the space, and the
        # earlier's bottom below the later's top plus the space.
        ("$row." + b_low, "$row." + a_high, above(b_bottom - a_top - space), why, ()),
        ("$row." + a_low, "$row." + b_high, above(a_bottom - b_top - space), why, ()),
    ]


def _frames_span(
    constraints: Constraints, placed: Rows, names: Sequence[str]
) -> tuple[list[tuple[str, Mapping[str, int]]], list[str], list[str]]:
    """The objective's span of frames side by side, their height, from the
    lowest of their rows' envelopes' bottoms to the highest of their tops,
    and their width, to the last frame's offset across; the ties of their
    gaps, between the frames from left to right and then each frame's
    rows' from the bottom up, each a variable of its own ($gap.<row>, the
    gap below the row); and the variables that it adds."""
    rows = placed.rows
    own: dict[str, list[int]] = {}
    for i, r in enumerate(rows):
        own.setdefault(r.frame, []).append(i)
    ties = ["$frame." + f.name for f in placed.frames[1:]]
    extra = ["$ceiling", "$floor"]
    for f in placed.frames:
        top, bottom = own[f.name][0], own[f.name][-1]
        constraints.add(
            names[top],
            "$ceiling",
            rows[top].envelope.y1 - rows[top].offset,
            "the frames' span",
        )
        constraints.add(
            "$floor",
            names[bottom],
            rows[bottom].offset - rows[bottom].envelope.y0,
            "the frames' span",
        )
        for u, v in reversed(list(pairwise(own[f.name]))):
            gap = "$gap." + rows[u].name
            constraints.summed(
                ((gap, 1), (names[u], -1), (names[v], 1)),
                0,
                f"the gap below {rows[u].name}",
            )
            ties.append(gap)
            extra.append(gap)
    levels: list[tuple[str, Mapping[str, int]]] = [
        ("the rows' span", {"$ceiling": 1, "$floor": -1}),
        ("the frames' width", {"$frame." + placed.frames[-1].name: 1}),
    ]
    return levels, ties, extra


def frame_gaps_at(
    placed: Rows, at: Mapping[str, int]
) -> tuple[tuple[int, ...], tuple[int, ...]] | None:
    """The gaps between each frame's rows (``Rows.adjacent``) and
    between the frames, left to right, where ``at`` puts the rows' and the
    frames' offsets; None where it puts every one where it stands. Each
    refused past the 64 bits in which the decision holds it."""
    rows = placed.rows

    def y(r: Row) -> int:
        return at.get("$row." + r.name, r.offset) - r.offset

    def x(f: Frame) -> int:
        return at.get("$frame." + f.name, f.offset) - f.offset

    if not any(y(r) for r in rows) and not any(x(f) for f in placed.frames):
        return None
    gaps = tuple(
        _gap_held(
            f"{rows[u].name} to {rows[v].name}",
            rows[u].envelope.y0 - rows[v].envelope.y1 + y(rows[u]) - y(rows[v]),
        )
        for u, v in placed.adjacent
    )
    apart = tuple(
        _gap_held(
            f"frame {a.name} to frame {b.name}",
            b.envelope.x0 - a.envelope.x1 + x(b) - x(a),
        )
        for a, b in pairwise(placed.frames)
    )
    return gaps, apart


def gaps_at(
    placed: Rows,
    names: Sequence[str],
    rows_at: Mapping[str, int],
    at: Mapping[str, int],
) -> tuple[int, ...] | None:
    """The gaps between ``placed``'s rows, top to bottom, where ``at`` puts
    the rows whose offsets' variables ``names`` give, top to bottom, each
    that it doesn't name where it stands (``rows_at``); None where it puts
    every row where it stands. Each refused past the 64 bits in which the
    decision holds it."""
    moved = {n: at[n] - rows_at[n] for n in names if n in at}
    if not any(moved.values()):
        return None
    return tuple(
        _gap_held(
            f"{upper.name} to {lower.name}",
            upper.envelope.y0 - lower.envelope.y1 + moved.get(u, 0) - moved.get(v, 0),
        )
        for upper, lower, u, v in zip(placed.rows, placed.rows[1:], names, names[1:])
    )


def moved_again(
    given: Rows,
    again: Rows,
    offsets: Mapping[str, int],
    pins: Mapping[str, Shape],
    objects: Mapping[str, Object],
    name: str,
) -> tuple[dict[str, Shape], dict[str, Object]]:
    """``pins`` and ``objects`` of the rows ``given`` where ``again``, the
    rows placed again at the gaps that the solve chose (``Snapshot.widened``,
    which the lowering's caller places), stands them: each that moves with a
    row by as much as the row, and across by as much as its frame
    (`_moved`); a LayoutError, for the cell ``name``, where a row or a frame
    of ``again`` stands elsewhere than the solve put it, by ``offsets``
    (`_strays`)."""
    stray = _strays(again, offsets)
    if stray:
        raise LayoutError(
            f"{name}: rows {', '.join(stray)} placed again at the "
            "gaps that the solve chose stand elsewhere than it put them, which "
            "placing them again moves as a whole"
        )
    return _moved(given, again, pins, objects)


def _strays(again: Rows, offsets: Mapping[str, int]) -> list[str]:
    """The rows and the frames of ``again``, the rows placed again, that
    stand elsewhere than ``offsets``, the solve's, put them, by their
    variables' names ($row.<name>, $frame.<name>)."""
    return [
        r.name
        for r in again.rows
        if r.offset != offsets.get("$row." + r.name, r.offset)
    ] + [
        "frame " + f.name
        for f in again.frames
        if f.offset != offsets.get("$frame." + f.name, f.offset)
    ]


def free_rows(placed: Rows | None, free_gaps: bool) -> tuple[list[str], list[str]]:
    """The native rows' offsets' variables, top to bottom, and where frames
    stand side by side the frames' across, and of them those that the solve
    decides with ``free_gaps``: every row's but the bottom one's, which
    stays where it is, as the room frees them (`lowest_room`), or with
    frames, as placing them again keeps them (`_frames_free`); every gap
    free, the pinned held after the discovery (`rows_in_solve`)."""
    if placed is None or len(placed.rows) < 2:
        return [], []
    if placed.frames:
        return _frames_free(placed, free_gaps)
    names = ["$row." + r.name for r in placed.rows]
    return names, names[:-1] if free_gaps else []


def _frames_free(placed: Rows, free: bool) -> tuple[list[str], list[str]]:
    """`free_rows` of frames side by side: the rows' offsets' variables, top
    to bottom, then the frames' across, left to right, and of them, where
    ``free``, each but the first frame's bottom row's and the first frame's,
    which stay where they are, as placing the frames again keeps them; a
    LayoutError where the first frame holds no row."""
    names = ["$row." + r.name for r in placed.rows]
    across = ["$frame." + f.name for f in placed.frames]
    if not free:
        return [*names, *across], []
    first = placed.frames[0].name
    within = [i for i, r in enumerate(placed.rows) if r.frame == first]
    if not within:
        raise LayoutError(
            f"frame {first} holds no row, where the first frame's bottom row "
            "stays where it stands as the rows are placed again"
        )
    bottom = max(within)
    return [*names, *across], [
        *(n for i, n in enumerate(names) if i != bottom),
        *across[1:],
    ]


def discovered(
    constraints: Constraints,
    placed: Rows | None,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations of the native rows whose offsets the solve decides, in
    the discovery problem (decisions/authored_routing.md, "The lowering's
    input, the IR and the statements, ..."), which the keep-off reads
    (`kept_off`), as the orders' candidates and the arrays' selection do:
    a stack's gaps, or each frame's, at least the least that placement
    gives them with no statement (`_gap_rows`), and frames side by side
    related as `_frame_rows` relates them; none where the solve decides no
    row's offset (``placed`` None)."""
    if placed is None:
        return
    rows = names[: len(placed.rows)]
    if placed.frames:
        _frame_rows(constraints, placed, rows, alike)
    else:
        _gap_rows(constraints, placed, rows, alike)


def rows_in_solve(
    constraints: Constraints,
    tech: Tech,
    placed: Rows | None,
    names: Sequence[str],
    big: int,
    dry: bool,
) -> tuple[
    list[tuple[str, Mapping[str, int]]], list[str], list[str], Callable[[], None]
]:
    """The objective's span of the native rows whose offsets the solve
    decides, a stack's or frames' side by side (`_frames_span`), whose
    relations in the discovery problem are `discovered`'s, its ties and
    the variables of its own; and what joins the solve after the discovery,
    which the lowering calls once it has found the orders that a picture
    leaves open: the bounds that statements give, but in the single-cut
    pass (``dry``), which frees every gap (`_stated_gaps`), the steps of
    the rows' latch-up limits (`_stepped_limits`), and the rules between
    frames' shapes (`_frames_later`); none where the solve decides no row's
    offset (``placed`` None)."""
    if placed is None:
        return [], [], [], lambda: None
    rows = names[: len(placed.rows)]
    if placed.frames:
        spans, ties, own = _frames_span(constraints, placed, rows)
        later = partial(_frames_later, constraints, tech, placed, rows, big, dry)
        return spans, ties, own, later
    later = partial(_stack_later, constraints, placed, rows, big, dry)
    return [("the rows' span", {names[0]: 1})], list(names[-2:0:-1]), [], later


def _stack_later(
    constraints: Constraints,
    placed: Rows,
    names: Sequence[str],
    big: int,
    dry: bool,
) -> None:
    """What joins the solve of a stack's rows, ``names`` their offsets'
    variables, after the discovery: the bounds that the layout's statements
    give the gaps, but in the single-cut pass (``dry``), which frees every
    gap (`_stated_gaps`); and the steps of the rows' latch-up limits, which
    the single-cut pass holds too (`_stepped_limits`)."""
    _stated_gaps(constraints, placed, names, dry)
    _stepped_limits(constraints, placed, big)


def _stepped_limits(constraints: Constraints, placed: Rows, big: int) -> None:
    """Each transistor row whose latch-up limit steps as the rows move apart
    (``Rows.stepped``) at one of its steps, a choice of the solve's:
    the step's reach, and the spaces from an n-well that it needs, each a
    difference of rows' offsets (decisions/rows.md, "As a lowering spreads
    the rows, ...")."""
    # The rows whose steps need the same spaces, each held by the same rows
    # at every step, share one choice's binaries: a point that keeps a
    # step's spaces holds each of those rows' reaches at every step below
    # it, which are no longer, so that the set is the one that a choice for
    # each row gives, with fewer binaries.
    shared: dict[object, list[Stepped]] = {}
    for stepped in placed.stepped:
        held = {(s.reach.lower, s.reach.upper) for s in stepped.steps}
        needs = tuple(
            (s.limit, tuple((a.lower, a.upper, a.least) for a in s.apart))
            for s in stepped.steps
        )
        shared.setdefault(needs if len(held) == 1 else stepped.row, []).append(stepped)
    for rows in shared.values():
        which = ", ".join(r.row for r in rows)
        steps = len(rows[0].steps)
        short = next((r for r in rows if len(r.steps) < steps), None)
        if short is not None:
            # A row whose limit is stated twice shares one choice: each
            # option holds every one of its statements at that step.
            raise LayoutError(
                f"rows {which} at a step of their latch-up distance: row "
                f"{short.row}'s limit is stated with {steps} steps and with "
                f"{len(short.steps)}, which one choice of a step can't hold"
            )
        options = [
            [
                *(_reached(r.steps[k].reach) for r in rows),
                *(
                    ("$row." + a.lower, "$row." + a.upper, a.least, a.reason, ())
                    for a in rows[0].steps[k].apart
                ),
            ]
            for k in range(len(rows[0].steps))
        ]
        constraints.one_of(
            "limit." + rows[0].row,
            options,
            f"rows {which} at a step of their latch-up distance",
            (),
            big,
        )


def _reached(reach: Reach) -> Difference:
    """``reach`` as a difference: row ``upper`` at most ``most`` above row
    ``lower``."""
    return ("$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason, ())


def _gap_rows(
    constraints: Constraints,
    placed: Rows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """The relations between the rows' offsets, ``names``, of a stack or of
    each frame, in the discovery problem: each gap at least the least that
    placement gives it with no statement (``Rows.least``), which the
    rules between the rows' shapes and the wells' spaces set; each
    transistor row within the latch-up distance of the tap rows that hold
    it, as every step of its limit holds it, measured with every gap at its
    least (``Rows.reaches``); each set of ``alike`` equal
    (`held_alike`)."""
    rows = placed.rows
    for (u, v), least in zip(placed.adjacent, placed.least, strict=True):
        between = f"{rows[u].name} above {rows[v].name}"
        constraints.add(names[v], names[u], least, f"{between} as far as the rules ask")
    for reach in placed.reaches:
        constraints.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )
    held_alike(constraints, placed, list(names), alike)


def _stated_gaps(
    constraints: Constraints, placed: Rows, names: Sequence[str], dry: bool
) -> None:
    """The bounds that the layout's statements give the gaps between the
    rows' offsets, ``names``, after the discovery: each gap at least as
    placed, which holds its stated least, and as placed where the layout
    pins it; none in the single-cut pass (``dry``), which frees every gap."""
    if dry:
        return
    rows = placed.rows
    free = placed.free or (False,) * len(placed.adjacent)
    for (u, v), loose in zip(placed.adjacent, free, strict=True):
        apart = rows[u].offset - rows[v].offset
        between = f"{rows[u].name} above {rows[v].name}"
        constraints.add(
            names[v], names[u], apart, f"{between} at least as far as placed"
        )
        if not loose:
            constraints.add(names[u], names[v], -apart, f"{between} as placed, pinned")
