"""The room that a lowering that can't hold reports
(``ConstraintError.room``): the least gaps between the native rows, and
between frames side by side, at which its constraints hold."""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from itertools import pairwise

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.lowering.constraints import Constraints, in_64_bits
from ic.ledare.layout.routing.lowering.failures import Undetermined
from ic.ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    FrameGap,
    Room,
    RowGap,
    Unanchored,
    UnspecifiedGeometry,
    Unwritable,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.results import Bounds, Made
from ic.ledare.layout.routing.lowering.rows import Rows
from ic.ledare.layout.statements import Alike, Stated


def reported(
    found: Made,
    placed: Rows,
    conflict: Conflict,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The room that an error reports: with the gaps that the layout pins
    held, where it lets some widen and that fits; else with every gap
    free, which says what pinned gap to free; each set of ``alike`` held
    equal either way."""
    if placed.any_free:
        held = _room(*found, placed, conflict, hold=True, alike=alike)
        if held is not None and held.widens:
            return held
    return _room(*found, placed, conflict, alike=alike)


def _room(
    constraints: Constraints,
    given: int,
    bounds: Bounds,
    placed: Rows | None,
    conflict: Conflict | None,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """What room between the ``placed`` rows ``constraints`` need, which
    can't hold as the rows are placed, for its ``conflict``: none to report
    where the conflict relates nothing across the rows (no y, such as a row
    of x alone, which no gap changes); else the least gaps at which they can
    hold, every row's order and x kept, and the room None where none can,
    or where the solve can't determine them, as where its least gaps depend
    on its box or it is unanchored, which it then says
    (``Room.undetermined``).

    The rows' offsets are freed, the bottom row's but kept where it is, and
    each row moves up by as much as the gaps below it widen: every gap at
    least as wide as placed, which kept the rows as far apart as the rules
    between them want, so that, wider, it does too; and each transistor row
    within the latch-up distance of the tap rows that hold it with every gap
    at its least (``Rows.reaches``): the one alone, or the two either
    side together, at the bound that every step holding it implies, the one
    rule that keeps rows together, a step's spaces (``Rows.stepped``)
    the solve's choice. The least gaps: the top row as low as it can be, the
    rows' span the least, then each row in turn from the bottom up. The
    accesses' landings are bounded by the native metal in their lanes but
    for what the relations prove them clear of with the rows free: a proof
    that holds only where the rows are placed may not hold further apart.

    ``given`` of the relations that ``constraints`` were given come before
    the accesses' ``bounds``, which are made again with the rows free. With
    ``hold``, the gaps that the layout pins (``Rows.free``, and
    between frames ``Rows.frames_free``) stay as they are."""
    if placed is None or conflict is None or len(placed.rows) < 2:
        return None
    if not across_rows(conflict, bool(placed.frames)):
        return None
    return lowest_room(constraints, given, bounds, placed, hold=hold, alike=alike)


def across_rows(conflict: Conflict, framed: bool) -> bool:
    """Whether ``conflict`` relates coordinates across native rows, which
    the gaps between them change: a y, or the cell's top or bottom edge;
    and where frames stand side by side (``framed``), an x, or the cell's
    left or right edge, which relate them across the frames. A conflict
    that relates none can't hold whatever the gaps. It reads each term's
    axis and edge (`Row.axes`, `Row.edges`), not its variable's name."""
    across = ("left", "right") if framed else ()
    return any(
        axis == "y"
        or edge in ("top", "bottom")
        or (framed and axis == "x")
        or edge in across
        for row in conflict.rows
        for axis, edge in zip(row.axes, row.edges, strict=True)
    )


def lowest_room(
    constraints: Constraints,
    given: int,
    bounds: Bounds,
    placed: Rows,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """The least gaps at which ``constraints`` hold, as ``_room`` finds
    them, whether or not they hold as the rows are placed, and each set of
    ``alike`` equal (``held_alike``). Its solve's work limit and a conflict
    of its solve whose text can't be written (`Unwritable`) end it, as they
    end the lowering; its other refusals give no room."""
    if placed.frames:
        return _frames_room(constraints, given, bounds, placed, hold=hold, alike=alike)
    if len(placed.rows) < 2:
        return None
    rows = placed.rows
    names = ["$row." + r.name for r in rows]
    try:
        freed = constraints.freed(names[:-1], given)
    except LayoutError:
        return None  # the relations don't hold freed as they did pinned
    free = placed.free or (False,) * (len(rows) - 1)
    for upper, lower, u, v, loose in zip(
        rows, rows[1:], names, names[1:], free, strict=False
    ):
        apart = upper.offset - lower.offset
        between = f"{upper.name} above {lower.name}"
        freed.add(v, u, apart, f"{between} at least as far as placed")
        if hold and not loose:
            freed.add(u, v, -apart, f"{between} as placed, pinned")
    for reach in placed.reaches:
        freed.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )
    try:
        held_alike(freed, placed, names, alike)
        for edge in bounds(freed)[0]:
            freed.add(*edge)
        lowest = freed.lowest(names[-2::-1], narrow=True)
    except ConstraintError as error:
        return Room(None, conflict=error.conflict)
    except (BoxDependent, Unanchored) as error:
        return Room(None, undetermined=_undetermined(error))
    except UnspecifiedGeometry:
        return Room(None)
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        return None  # the solver didn't settle it
    lowest[names[-1]] = rows[-1].offset
    gaps: list[RowGap] = []
    for upper, lower, u, v, loose in zip(
        rows, rows[1:], names, names[1:], free, strict=False
    ):
        apart = upper.envelope.y0 - lower.envelope.y1
        least = apart + (lowest[u] - upper.offset) - (lowest[v] - lower.offset)
        between = f"{upper.name} to {lower.name}"
        gaps.append(
            RowGap(
                upper.name,
                lower.name,
                _gap_held(between, apart),
                _gap_held(between, least),
                loose,
            )
        )
    return Room(tuple(gaps))


def _gap_held(between: str, value: int) -> int:
    """``value``, the room's gap ``between`` two rows or frames, which its
    message holds in 64 bits: refused past them, before a `RowGap` or a
    `FrameGap` holds it, a value derived from the request that the lowering
    doesn't take (decisions/authored_routing.md, "The lowering's requests
    and its results ... are messages ...")."""
    if not in_64_bits(value):
        raise LayoutError(
            f"the gap {between}: {value} nm, past the 64 bits in which its message "
            "holds it"
        )
    return value


def _undetermined(error: BoxDependent | Unanchored) -> Undetermined:
    """Why a room's solve couldn't determine its gaps (Room.undetermined),
    as ``error`` says: what nothing anchors, or, with nothing, its box."""
    if isinstance(error, Unanchored):
        return Undetermined(tuple(error.names))
    return Undetermined()


def stated_alike(
    placed: Rows | None, stated: Sequence[Stated]
) -> tuple[tuple[int, ...], ...]:
    """The sets of gaps between ``placed``'s rows that ``stated`` holds
    equal (`Alike`), each gap by its place in ``Rows.adjacent``, the sets
    and the gaps in each in the order stated: what `held_alike` and the
    rows' places hold equal; none where the rows aren't native. A
    LayoutError where a gap isn't two adjacent rows of one frame."""
    if placed is None:
        return ()
    names = [r.name for r in placed.rows]
    index = {(names[u], names[v]): k for k, (u, v) in enumerate(placed.adjacent)}
    found: list[tuple[int, ...]] = []
    for statement in stated:
        if not isinstance(statement, Alike):
            continue
        for gap in statement.gaps:
            if gap not in index:
                raise LayoutError(
                    f"{statement}: {gap[0]} and {gap[1]} aren't two adjacent rows "
                    "of one frame, the first above the second"
                )
        found.append(tuple(index[gap] for gap in statement.gaps))
    return tuple(found)


def held_alike(
    freed: Constraints,
    placed: Rows,
    names: Sequence[str],
    alike: Sequence[Sequence[int]],
) -> None:
    """Hold each set of ``alike``'s gaps between ``placed``'s rows (by their
    place in ``Rows.adjacent``) equal in ``freed``, whose variables
    ``names`` are the rows' offsets: a gap is the difference of its two
    rows' offsets and what it was placed at beyond it, so two gaps equal are
    a relation of four offsets, of the rows that no relation frees as of
    those that it does. A pinned gap among them is held as placed, so the
    others are held to it."""
    rows = placed.rows

    def gap(k: int) -> tuple[int, int, int, str]:
        u, v = placed.adjacent[k]
        upper, lower = rows[u], rows[v]
        apart = upper.envelope.y0 - lower.envelope.y1
        named = f"{upper.name} to {lower.name}"
        return u, v, apart - upper.offset + lower.offset, named

    for images in alike:
        u, v, c, named = gap(images[0])
        for k in images[1:]:
            u2, v2, c2, image = gap(k)
            freed.summed(
                ((names[u], 1), (names[v], -1), (names[u2], -1), (names[v2], 1)),
                c2 - c,
                f"the gap {named} as wide as {image}, its image under the "
                "picture's symmetry",
            )


def _frames_room(
    constraints: Constraints,
    given: int,
    bounds: Bounds,
    placed: Rows,
    *,
    hold: bool = False,
    alike: Sequence[Sequence[int]] = (),
) -> Room | None:
    """``lowest_room`` where frames stand side by side: each frame's rows'
    offsets freed but its aligned row's (``Rows.aligned``), held where
    it stands, as the single-cut pass's relations, which free every row,
    don't hold it, so that the alignment holds; and each frame's offset
    across freed but the first's, each gap between the frames at least as
    wide as placed, the rules between their shapes where they stand. With
    ``hold``, the gaps that the layout pins stay as they are, between the
    frames as between the rows. The least gaps: the frames' span the
    least, then their width, then each row in turn, from the aligned row
    on, as near it as it can be, then each frame as far left as it can
    be."""
    rows = placed.rows
    names = ["$row." + r.name for r in rows]
    top = placed.align == "top"
    bottom = placed.align == "bottom"
    own: dict[str, list[int]] = {}
    for i, r in enumerate(rows):
        own.setdefault(r.frame, []).append(i)
    aligned = dict(zip((f.name for f in placed.frames), placed.aligned, strict=True))
    kept = set(aligned.values())
    frames = ["$frame." + f.name for f in placed.frames]
    try:
        freed = constraints.freed(
            [n for i, n in enumerate(names) if i not in kept] + frames[1:], given
        )
    except LayoutError:
        return None  # the relations don't hold freed as they did pinned
    _frames_held(freed, placed, names, kept, hold)
    ties = _frames_span_least(freed, placed, own, aligned, names, frames)
    span = (
        {"$floor": -1}
        if top
        else {"$ceiling": 1}
        if bottom
        else {"$ceiling": 1, "$floor": -1}
    )
    try:
        held_alike(freed, placed, names, alike)
        for edge in bounds(freed)[0]:
            freed.add(*edge)
        values = freed.least(span, {"$width": 1}, ties)
    except ConstraintError as error:
        return Room(None, conflict=error.conflict, framed=True)
    except (BoxDependent, Unanchored) as error:
        return Room(None, framed=True, undetermined=_undetermined(error))
    except UnspecifiedGeometry:
        return Room(None, framed=True)
    except (WorkLimit, Unwritable):
        raise
    except LayoutError:
        return None  # the solver didn't settle it
    for i in kept:
        values[names[i]] = rows[i].offset
    values[frames[0]] = placed.frames[0].offset
    gaps, between = _frames_gaps(placed, names, values)
    return Room(gaps, frames=between, framed=True)


def _frames_held(
    freed: Constraints,
    placed: Rows,
    names: Sequence[str],
    kept: Collection[int],
    hold: bool,
) -> None:
    """``freed``, the relations of frames side by side with their rows'
    and frames' offsets freed (`_frames_room`), with each frame's aligned
    row held where it stands (``kept``), each gap between the rows and
    between the frames at least as wide as placed, and, with ``hold``,
    those that the layout pins as they are, a gap of rows that the layout
    states none of pinned, and the rows' latch-up reaches."""
    rows = placed.rows
    # None of the gaps stated is each pinned, as the decoding and the
    # passes read it (`row_places._stated_gaps`).
    free = placed.free or (False,) * len(placed.adjacent)
    # In the rows' order, which the room's rows keep: frame by frame.
    for i in sorted(kept):
        why = "the alignment, where it stands"
        freed.add("$zero", names[i], rows[i].offset, why)
        freed.add(names[i], "$zero", -rows[i].offset, why)
    for (u, v), loose in zip(placed.adjacent, free, strict=True):
        upper, lower = rows[u], rows[v]
        apart = upper.offset - lower.offset
        between = f"{upper.name} above {lower.name}"
        freed.add(names[v], names[u], apart, f"{between} at least as far as placed")
        if hold and not loose:
            freed.add(names[u], names[v], -apart, f"{between} as placed, pinned")
    for (a, b), loose in zip(pairwise(placed.frames), placed.frames_free, strict=True):
        apart = b.offset - a.offset
        between = f"frame {b.name} right of frame {a.name}"
        freed.add(
            "$frame." + a.name,
            "$frame." + b.name,
            apart,
            f"{between} at least as far as placed",
        )
        if hold and not loose:
            freed.add(
                "$frame." + b.name, "$frame." + a.name, -apart, f"{between}, pinned"
            )
    for reach in placed.reaches:
        freed.add(
            "$row." + reach.upper, "$row." + reach.lower, -reach.most, reach.reason
        )


def _frames_span_least(
    freed: Constraints,
    placed: Rows,
    own: Mapping[str, Sequence[int]],
    aligned: Mapping[str, int],
    names: Sequence[str],
    frames: Sequence[str],
) -> list[str]:
    """``freed`` with the frames' span (`_frames_room`), from the aligned
    rows to the furthest of the others' envelopes, below them and above
    them, and their width, to the last frame's envelope; and the ties by
    which their least gaps are taken: each row from its frame's aligned
    one on, as near it as it can be, then each frame but the first."""
    rows = placed.rows
    top = placed.align == "top"
    bottom = placed.align == "bottom"
    ties: list[str] = []
    for f in placed.frames:
        indices = own[f.name]
        if not bottom:
            lowest = rows[indices[-1]]
            freed.add(
                "$floor",
                "$row." + lowest.name,
                lowest.offset - f.envelope.y0,
                "the frames' span",
            )
        if not top:
            upper = rows[indices[0]]
            freed.add(
                "$row." + upper.name,
                "$ceiling",
                f.envelope.y1 - upper.offset,
                "the frames' span",
            )
        # Each row as near the aligned one as it can be, from it on: below
        # it, as high as it can be, its image as low; above it, as low.
        at = indices.index(aligned[f.name])
        for i in indices[at + 1 :]:
            freed.reflected("$high." + rows[i].name, names[i], 0, "a row's height")
            ties.append("$high." + rows[i].name)
        ties += [names[i] for i in indices[at - 1 :: -1] if at > 0]
    last = placed.frames[-1]
    freed.add(frames[-1], "$width", last.envelope.x1 - last.offset, "the frames' width")
    ties += frames[1:]
    return ties


def _frames_gaps(
    placed: Rows, names: Sequence[str], values: Mapping[str, int]
) -> tuple[tuple[RowGap, ...], tuple[FrameGap, ...]]:
    """The gaps between each frame's rows and between the frames, left to
    right, as placed and where ``values``, the least room's, put them."""
    rows = placed.rows
    # None of the gaps stated is each pinned (`_frames_held`).
    free = placed.free or (False,) * len(placed.adjacent)
    gaps: list[RowGap] = []
    for (u, v), loose in zip(placed.adjacent, free, strict=True):
        apart = rows[u].envelope.y0 - rows[v].envelope.y1
        least = (
            apart
            + (values[names[u]] - rows[u].offset)
            - (values[names[v]] - rows[v].offset)
        )
        named = f"{rows[u].name} to {rows[v].name}"
        gaps.append(
            RowGap(
                rows[u].name,
                rows[v].name,
                _gap_held(named, apart),
                _gap_held(named, least),
                loose,
                rows[u].frame,
            )
        )
    between: list[FrameGap] = []
    for (a, b), loose in zip(pairwise(placed.frames), placed.frames_free, strict=True):
        apart = b.envelope.x0 - a.envelope.x1
        least = (
            apart
            + (values["$frame." + b.name] - b.offset)
            - (values["$frame." + a.name] - a.offset)
        )
        named = f"frame {a.name} to frame {b.name}"
        between.append(
            FrameGap(
                a.name, b.name, _gap_held(named, apart), _gap_held(named, least), loose
            )
        )
    return tuple(gaps), tuple(between)
