"""For tests that rows with derived gaps draw the cells that they draw
stated (decisions/routing.md, "A gap between native rows is
pinned, or at least a value, ..."): the gaps between a layout's rows as a
lowering placed them (`placed`); what its lowerings reported of the values
that they took, pinned (`chosen`, routing/pins.py's `pinning`): each room
of the vias' cuts that no statement gave, `two_cuts` or `single_cuts`, a
group's whole, each open order that none gave, `order`, each side that the
solve chose, `side`, and the gaps where the last lowering stood the rows
(`pinned_gaps`); the rows' declarations with those gaps pinned
(`pinned_declarations`), which a test gives the drawing program's steps
with the statements before its `Expanded`'s (stick/edited_steps.py,
`TestEdits`), or the Python drawing's `place_rows` or `place_frames` given
them, with statements after it (`stated`), so that a test draws the layout
again at them, each whole choice together or alone: a group's room, an
order or a gap (``only``); what the two drawings differ in (`compared`),
and the ways and the orders that each took (`ways_taken`,
`orders_taken`); and what the lowerings found in their discovery problems
(`discovered`), which no statement of a gap changes, with how many orders'
candidates and vias held apart that holds (`candidates_found`,
`vias_held`), which a test that compares discoveries asserts positive; and
what each lowering drew, the drawing program's (`--drawn`, a drawer's
`DrawnLayout.lowered`) or the Python's (`lowerings`, through
`lowered.lower`, and through each other lowering that a caller names), of
which each drawing's two levels of the objective that differ from its
decide pass's (`levels_unlike`). So the tests that use it test the
lowering's report itself (`Drawn.choices`, `Layout.lowered_choices`).

framework_tests/derived_gaps_test.py holds the blocks' layouts to it on
the drawing program's data, which `//ledare/...` doesn't run; the cases'
derived_gaps_test (ledare/layout/stick/cases) holds Ledare's cases on
Stick to it, on the Python drawing's until it moves
(proposals/layout_in_rust.md, "The tests of the Python drawing's own
state"). They complement each other: an order that the lowering kept from
nearer rows moved a frames case's cells where no block's moved, and one
kept differently moved a block's where no case's did.
"""

from __future__ import annotations

import contextlib
from collections import Counter
from collections.abc import Callable, Iterator, Mapping, Sequence
from contextlib import contextmanager
from dataclasses import dataclass, replace
from itertools import accumulate
from typing import Any, Protocol
from unittest import mock

from ledare.layout import cell_pb2
from ledare.layout.choices import Choices
from ledare.layout.layout import Layout, Stated
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.lowering.results import Candidates, Clusters, Drawn
from ledare.layout.routing.lowering.rows import Rows
from ledare.layout.routing.pins import Pins, pinning
from ledare.layout.rows.declarations_pb2 import Declarations, StatedGap
from ledare.layout.rows.native import (
    Align,
    Frame,
    Gap,
    Native,
    NativeRows,
    at_least,
    auto,
)
from ledare.layout.statements import Ordered


@dataclass(frozen=True)
class Gaps:
    """The gaps between a layout's rows as placed, in nm: between each
    frame's rows, frame by frame, top to bottom, and between the frames,
    left to right (None where one frame is placed, by `place_rows`); and
    whether the layout lets any of them widen."""

    rows: tuple[tuple[int, ...], ...]
    frames: tuple[int, ...] | None
    free: bool


def placed(native: NativeRows | Rows) -> Gaps:
    """The gaps between ``native``'s rows, and between its frames, as they
    stand."""
    rows = native.rows
    if not native.frames:
        between = tuple(
            upper.envelope.y0 - lower.envelope.y1
            for upper, lower in zip(rows, rows[1:], strict=False)
        )
        return Gaps((between,), None, native.any_free)
    by_frame = tuple(
        tuple(
            rows[i].envelope.y0 - rows[j].envelope.y1
            for i, j in native.adjacent
            if rows[i].frame == f.name
        )
        for f in native.frames
    )
    frames = tuple(
        right.envelope.x0 - left.envelope.x1
        for left, right in zip(native.frames, native.frames[1:], strict=False)
    )
    return Gaps(by_frame, frames, native.any_free)


# The reason of the statements of single cuts that pin the rooms that the
# solve took one cut at (`chosen`), whose records in the cell, and the cuts
# of the vias that they name, `compared` leaves out.
CHOSEN = "the solve's choice"


def chosen(lowered_choices: Sequence[Choices]) -> Pins:
    """What pins the values that a layout's lowerings took, as each
    reported them, ``lowered_choices``, in the order lowered: the drawing
    program's lowering's (`Drawn.choices`, of a drawer's
    `DrawnLayout.lowered`), or the Python drawing's
    (`Layout.lowered_choices`) until its tests move (`pinning`, for the reason
    `CHOSEN`): each room that no statement of the layout's gave, a group's
    whole, each open order that none gave, and each side that the solve
    chose, of every lowering in the order lowered, which a layout states
    before its first; and the gaps
    where the last lowering stood the rows, where the layout places them
    again. A room or an order that the layout states is its own, which it
    states again when drawn again: so a test that states these pins whole
    choices at the value that the solve took, which keep every other
    choice (decisions/routing.md, "The lowering's input, the IR
    and the statements, ...")."""
    each = [pinning(c, why=CHOSEN) for c in lowered_choices]
    last = each[-1] if each else Pins()
    return Pins(
        rooms=tuple(r for p in each for r in p.rooms),
        orders=tuple(o for p in each for o in p.orders),
        sides=tuple(d for p in each for d in p.sides),
        gaps=last.gaps,
        frame_gaps=last.frame_gaps,
    )


def pinned_gaps(pins: Pins, native: NativeRows | Rows) -> Gaps:
    """The gaps that ``pins`` pins between ``native``'s rows, as `stated`
    takes them: each of its frames' by the frame's name, in its order,
    none where the pins give a frame none, and the frames', None where one
    frame is placed; whether ``native`` lets any of them widen."""
    if not native.frames:
        return Gaps((pins.gaps.get("", ()),), None, native.any_free)
    return Gaps(
        tuple(pins.gaps.get(f.name, ()) for f in native.frames),
        pins.frame_gaps,
        native.any_free,
    )


def ways_taken(lowered_choices: Sequence[Choices]) -> dict[str, str]:
    """The way of each via's cuts that a layout's lowerings took, as they
    reported their choices, ``lowered_choices`` (`chosen`), "x", "y" or
    "one", by via (`Choices.ways`), every lowering's, those that the layout
    states among them."""
    found: dict[str, str] = {}
    for choices in lowered_choices:
        found.update(choices.ways())
    return found


def orders_taken(lowered_choices: Sequence[Choices]) -> list[str]:
    """The orders that a layout's lowerings took, as they reported their
    choices, ``lowered_choices`` (`chosen`), as `order` states them, sorted,
    the forced and the stated among them (`OrderTaken`)."""
    return sorted(str(o.order) for c in lowered_choices for o in c.orders)


@contextmanager
def lowerings(*also: tuple[object, str]) -> Iterator[list[DrawnGraph]]:
    """What each lowering drawn within it drew, in the order drawn: a stick
    diagram's or a procedural layout's (`lowered.apply_lowering`, which
    calls `lowered.lower`), and each through a lowering of ``also``'s, an
    object and the name of its attribute that lowers (the pictures'
    `expansion.lower`)."""
    found: list[DrawnGraph] = []

    def recording(lower: Callable[..., DrawnGraph]) -> Callable[..., DrawnGraph]:
        # Each name's lowering as it stands, so that another context's
        # recording within or around this one, `discovered`'s, records too.
        def lowering(*args: Any, **kwargs: Any) -> DrawnGraph:
            drawn = lower(*args, **kwargs)
            found.append(drawn)
            return drawn

        return lowering

    with contextlib.ExitStack() as patches:
        for owner, name in ((lowered, "lower"), *also):
            patches.enter_context(
                mock.patch.object(owner, name, recording(getattr(owner, name)))
            )
        yield found


def levels_unlike(
    drawn: Sequence[Drawn | DrawnGraph],
) -> tuple[tuple[int, int], ...]:
    """Of each of ``drawn`` whose decide pass solved, in their order, its
    wire length and its bounded edges' reach, in nm, less its decide pass's
    at that pass's point (`Drawn.decided`), where either differs: what the
    drawing program's lowering drew (a drawer's `DrawnLayout.lowered`), or
    the Python's (`lowerings`) until its tests move. The
    draw pass is to draw what the decide pass decided, so each is a place
    where the two passes' models differ (docs/proposals/done/lowering_objective.md,
    "What the passes disagree on")."""
    return tuple(
        (
            d.objective.wire_length - d.decided.wire_length,
            d.objective.bounded_edges - d.decided.bounded_edges,
        )
        for d in drawn
        if d.decided is not None
        and (
            d.objective.wire_length != d.decided.wire_length
            or d.objective.bounded_edges != d.decided.bounded_edges
        )
    )


def points_unlike(
    drawn: Sequence[Drawn | DrawnGraph],
) -> tuple[tuple[str, tuple[int, int] | None, tuple[int, int] | None], ...]:
    """Of each of ``drawn`` whose decide pass solved, in their order, each
    node that it drew elsewhere than at its decide pass's point
    (`Drawn.decided_points`, as `levels_unlike` reads it), by name, with where it drew it and where
    that pass put it, None where one of the two has no point of it. The
    drawing draws the decided point (docs/proposals/done/lowering_objective.md,
    "The invariant"), so each is a place where it doesn't."""
    found: list[tuple[str, tuple[int, int] | None, tuple[int, int] | None]] = []
    for d in drawn:
        if d.decided is None:
            continue
        at = {n: (x, y) for n, x, y in d.points}
        decided = {n: (x, y) for n, x, y in d.decided_points}
        for name in sorted(at.keys() | decided.keys()):
            if at.get(name) != decided.get(name):
                found.append((name, at.get(name), decided.get(name)))
    return tuple(found)


def points_decided(drawn: Sequence[Drawn | DrawnGraph]) -> int:
    """How many nodes' points the decide passes of ``drawn`` report, which
    `points_unlike` compares."""
    return sum(len(d.decided_points) for d in drawn if d.decided is not None)


@contextmanager
def discovered(*also: tuple[object, str]) -> Iterator[list[tuple[str, object]]]:
    """What the lowerings drawn within it found in their discovery problems
    (decisions/routing.md, "The lowering's input, the IR and the
    statements, ..."), in the order found (`Discovery.passes`): each pass's
    vias that the arrays' rule holds apart, the decide pass's ("arrays"),
    and its orders' candidates, the forced and those of two relations
    ("orders"). The list is filled as it exits. It reads each lowering
    that `lowerings` records, through `lowered.lower` and ``also``'s, each
    once and in the order drawn (`DrawnGraph.discovery`)."""
    said: list[tuple[str, object]] = []
    with lowerings(*also) as drawn:
        yield said
    said.extend(discovery_of(drawn))


def discovery_of(drawn: Sequence[Drawn | DrawnGraph]) -> list[tuple[str, object]]:
    """What ``drawn``'s lowerings found in their discovery problems, as
    `discovered` lists it: the drawing program's lowering's (a drawer's
    `DrawnLayout.lowered`), or the Python's (`lowerings`) until its tests
    move."""
    said: list[tuple[str, object]] = []
    for lowering in drawn:
        for f in lowering.discovery.passes:
            if f.clusters is not None:
                said.append(("arrays", f.clusters))
            if f.candidates is not None:
                said.append(("orders", f.candidates))
    return said


def candidates_found(said: Sequence[tuple[str, object]]) -> int:
    """How many orders' candidates ``said``, as `discovered` lists it,
    holds: the forced and those of two relations, every pass's. A test
    that compares two discoveries asserts it positive where its lowerings
    find candidates, so that a recording that lists nothing fails."""
    return sum(
        len(f.forced) + len(f.pairs)
        for kind, f in said
        if kind == "orders" and isinstance(f, Candidates)
    )


def vias_held(said: Sequence[tuple[str, object]]) -> int:
    """How many pairs of vias, each on its cut layer, ``said``, as
    `discovered` lists it, holds apart by the arrays' rule
    (`Clusters.pairs`), every pass's. A test that compares the arrays' selections asserts it
    positive, as `candidates_found`."""
    return sum(
        len(f.pairs) for kind, f in said if kind == "arrays" and isinstance(f, Clusters)
    )


@contextmanager
def stated(
    pinned: Gaps,
    statements: Sequence[Stated] = (),
    *,
    pin: bool = True,
    only: int | None = None,
    least: bool = False,
) -> Iterator[list[str]]:
    """The layout's `place_rows`, or `place_frames`, given ``pinned``,
    each a number of nm, and after it ``statements`` stated, as a lowering
    reported its rooms, its orders and its sides pinned (`chosen`'s
    ``statements``); without ``pin``, the call that ``pinned`` matches
    keeps the gaps that the layout gives it, and only the statements are
    stated, as a block that states its rooms does; with ``only``, the gap
    at that place among the gaps, the rows' frame by frame and then the
    frames' (`NativeRows.free` and ``frames_free``), is pinned alone, every
    other as the layout gives it; with ``least``, each gap that it pins is stated at
    least its value (`at_least`) rather than pinned. It yields what each
    call that it changed placed, for the test to check that it changed the
    layout's one call."""
    changed: list[str] = []
    place_rows = Layout.place_rows
    place_frames = Layout.place_frames

    def stating(layout: Layout) -> None:
        if statements:
            layout.state(*statements)

    def rows(
        layout: Layout,
        *native: Native,
        gaps: Sequence[Gap] = (),
        rail_widths: Mapping[str, int] | None = None,
    ) -> NativeRows:
        if pinned.frames is None and len(native) == len(pinned.rows[0]) + 1:
            changed.append(f"place_rows of {len(native)} rows")
            gaps = _pinned(pinned.rows[0], gaps, only, least=least) if pin else gaps
            placed = place_rows(layout, *native, gaps=gaps, rail_widths=rail_widths)
            stating(layout)
            return placed
        return place_rows(layout, *native, gaps=gaps, rail_widths=rail_widths)

    def frames(
        layout: Layout,
        *native: Frame,
        gaps: Sequence[Gap] = (),
        align: Align,
        rail_widths: Mapping[str, int] | None = None,
    ) -> NativeRows:
        if (
            pinned.frames is not None
            and len(native) == len(pinned.rows)
            and len(native) == len(pinned.frames) + 1
        ):
            changed.append(f"place_frames of {len(native)} frames")
            if pin:
                first = list(accumulate(map(len, pinned.rows), initial=0))
                native = tuple(
                    replace(f, gaps=_pinned(between, f.gaps, only, start, least))
                    for f, between, start in zip(
                        native, pinned.rows, first, strict=False
                    )
                )
                gaps = _pinned(pinned.frames, gaps, only, first[-1], least)
            placed = place_frames(
                layout, *native, gaps=gaps, align=align, rail_widths=rail_widths
            )
            stating(layout)
            return placed
        return place_frames(
            layout, *native, gaps=gaps, align=align, rail_widths=rail_widths
        )

    with (
        mock.patch.object(Layout, "place_rows", rows),
        mock.patch.object(Layout, "place_frames", frames),
    ):
        yield changed


def pinned_declarations(
    declared: Declarations,
    pinned: Gaps,
    *,
    only: int | None = None,
    least: bool = False,
) -> Declarations:
    """``declared``, the rows' declarations as the front end or the host
    wrote them, with the gaps ``pinned``, each a number of nm, as `stated`
    gives them to the placement, for a test that edits the drawing
    program's data (stick/edited_steps.py, `TestEdits`): each frame's gaps
    between its rows, and the gaps between the frames, where it places
    frames; with ``only``, the gap at that place alone, every other as
    declared, ``auto`` where none is; with ``least``, each pinned gap at
    least its value. A pinned gap names no statement that states it
    (`StatedGap.source`), as a gap that `stated` gives the placement
    doesn't."""
    out = Declarations()
    out.CopyFrom(declared)
    if pinned.frames is None:
        (frame,) = out.frames
        given = list(frame.gaps)
        del frame.gaps[:]
        frame.gaps.extend(_pinned_messages(pinned.rows[0], given, only, 0, least))
        return out
    first = list(accumulate(map(len, pinned.rows), initial=0))
    for frame, between, start in zip(out.frames, pinned.rows, first, strict=False):
        given = list(frame.gaps)
        del frame.gaps[:]
        frame.gaps.extend(_pinned_messages(between, given, only, start, least))
    given = list(out.gaps)
    del out.gaps[:]
    out.gaps.extend(_pinned_messages(pinned.frames, given, only, first[-1], least))
    return out


def _pinned_messages(
    at: Sequence[int],
    given: Sequence[StatedGap],
    only: int | None,
    start: int,
    least: bool,
) -> list[StatedGap]:
    """`_pinned`'s gaps as declarations state them: ``at``, pinned, or
    with ``least`` each at least its value; with ``only``, ``given``, each
    that it omits ``auto``, at least 0, but the gap at place ``only`` so."""
    own = [StatedGap(at_least=g) if least else StatedGap(nm=g) for g in at]
    if only is None:
        return own
    return [
        own[i]
        if start + i == only
        else given[i]
        if i < len(given)
        else StatedGap(at_least=0)
        for i in range(len(at))
    ]


def _pinned(
    at: Sequence[int],
    given: Sequence[Gap],
    only: int | None,
    start: int = 0,
    least: bool = False,
) -> tuple[Gap, ...]:
    """The gaps ``at``, pinned, or with ``least`` each at least its value;
    with ``only``, ``given``, each that it omits ``auto``, but the gap at
    place ``only`` so, where the gaps' places start at ``start``."""
    own = [at_least(g) if least else g for g in at]
    if only is None:
        return tuple(own)
    return tuple(
        own[i] if start + i == only else given[i] if i < len(given) else auto
        for i in range(len(at))
    )


@dataclass(frozen=True)
class Compared:
    """Two drawings of a layout, at its derived gaps and at them stated:
    whether their cells are the same, and whether the stated drawing took
    no order that the derived one didn't, by its lowerings' choices
    (``same_orders``, `Layout.lowered_choices`: an order of the same pair
    and relation, on the same layers or some of them, as rows held where
    the solve put them prove some pairs apart that rows free to move
    don't, which then need no order or fewer layers); the gaps where each
    placed its rows, and, where the cells differ, how (`unlike`)."""

    same_cells: bool
    same_orders: bool
    derived_gaps: Gaps
    stated_gaps: Gaps
    unlike: str


class ProgramDrawing(Protocol):
    """What `Drawing.of_program` reads of a drawer's `DrawnLayout`
    (stick/diagram.py), which this package's layer may not name."""

    @property
    def library(self) -> cell_pb2.Library: ...

    @property
    def rows(self) -> Rows | None: ...

    @property
    def lowered(self) -> Drawn: ...


@dataclass(frozen=True)
class Drawing:
    """A drawing as `compared` reads it: its cells' Library, as the build
    writes it, the rows that it drew on and what its lowerings chose, in
    the order lowered: the drawing program's, of a drawer's `DrawnLayout`
    (its `library`, the rows as it drew them, `rows`, in the lowering's own
    types, and its lowering's `Drawn.choices`), or the Python drawing's
    (`of_layout`, its `NativeRows`), until its tests move."""

    library: cell_pb2.Library
    native: NativeRows | Rows
    lowered_choices: tuple[Choices, ...]

    @staticmethod
    def of_program(drawn: ProgramDrawing) -> Drawing:
        """``drawn``'s, a drawer's `DrawnLayout`, read back from what the
        drawing program wrote: its block's own lowering's choices, as it
        draws no subcells that a test compares."""
        rows = drawn.rows
        assert rows is not None, "a drawing that a test compares places rows"
        return Drawing(drawn.library, rows, (drawn.lowered.choices,))

    @staticmethod
    def of_layout(layout: Layout, pdk: str) -> Drawing:
        """``layout``'s, drawn by the Python's drawing step, on ``pdk``."""
        native = layout.native_rows
        assert native is not None, f"{layout.schematic.name} places no native rows"
        return Drawing(layout.cell.library(pdk), native, tuple(layout.lowered_choices))


def compared(derived: Drawing | Layout, pinned: Drawing | Layout, pdk: str) -> Compared:
    """``derived`` against ``pinned``, the layout drawn again with
    ``derived``'s gaps stated, on ``pdk``, their cells but for what
    `stated`'s statement of single cuts records in them (`_unstated`): two
    drawings of the drawing program's, or of the Python's
    (`Drawing.of_layout`) until its tests move."""
    a, b = (
        d if isinstance(d, Drawing) else Drawing.of_layout(d, pdk)
        for d in (derived, pinned)
    )
    cells_a = _unstated(a.library)
    cells_b = _unstated(b.library)
    same = cells_a.SerializeToString(deterministic=True) == cells_b.SerializeToString(
        deterministic=True
    )
    return Compared(
        same,
        orders_within(
            _orders_taken(b.lowered_choices), _orders_taken(a.lowered_choices)
        ),
        placed(a.native),
        placed(b.native),
        "" if same else unlike(cells_a, cells_b),
    )


def _orders_taken(lowered_choices: Sequence[Choices]) -> list[Ordered]:
    """The orders that a layout's lowerings took (`OrderTaken`), as they
    reported their choices, ``lowered_choices``, each as `order` states it,
    in the order reported: one pair and relation may be taken more than
    once, on different layers."""
    return [taken.order for choices in lowered_choices for taken in choices.orders]


def orders_within(taken: Sequence[Ordered], among: Sequence[Ordered]) -> bool:
    """Whether each order of ``taken`` is one of ``among``'s: of its pair and
    relation, on a scope that holds its layers, an empty scope holding every
    layer. Every scope of a pair counts, whatever the order of the records."""
    scopes: dict[tuple[str, str, str], list[frozenset[str]]] = {}
    for o in among:
        scopes.setdefault((o.first, o.second, o.relation), []).append(
            frozenset(o.layers)
        )
    return all(
        any(
            not scope or bool(o.layers) and frozenset(o.layers) <= scope
            for scope in scopes.get((o.first, o.second, o.relation), ())
        )
        for o in taken
    )


def _unstated(library: cell_pb2.Library) -> cell_pb2.Library:
    """``library`` without what `stated`'s statement of single cuts records
    in its cells (`CHOSEN`): the statement, and the cuts that the vias that
    it names drew."""
    out = cell_pb2.Library()
    out.CopyFrom(library)
    for cell in out.cells:
        geometry = cell.geometry
        named = {v for s in geometry.single_cuts if s.why == CHOSEN for v in s.at}
        kept = [s for s in geometry.single_cuts if s.why != CHOSEN]
        cuts = [c for c in geometry.named_cuts if c.via not in named]
        del geometry.single_cuts[:]
        geometry.single_cuts.extend(kept)
        del geometry.named_cuts[:]
        geometry.named_cuts.extend(cuts)
    return out


def unlike(a: cell_pb2.Library, b: cell_pb2.Library) -> str:
    """How two libraries differ, for a failure or a pin: the cells that
    only one has, and in each cell that both have, the shapes that only one
    has, by layer, and how many of its pins and placements differ; or that
    they differ in nothing else that this reads."""

    def shapes(cell: cell_pb2.Cell) -> Counter[tuple[object, ...]]:
        return Counter(
            (s.layer, s.net, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)
            for s in cell.geometry.shapes
        )

    def pins(cell: cell_pb2.Cell) -> Counter[bytes]:
        return Counter(
            p.SerializeToString(deterministic=True) for p in cell.geometry.pins
        )

    def placements(cell: cell_pb2.Cell) -> Counter[bytes]:
        return Counter(
            p.SerializeToString(deterministic=True) for p in cell.geometry.placements
        )

    by_name = {c.name: c for c in a.cells}, {c.name: c for c in b.cells}
    said: list[str] = []
    for name in sorted(by_name[0].keys() ^ by_name[1].keys()):
        said.append(f"cell {name} only {'derived' if name in by_name[0] else 'stated'}")
    for name in sorted(by_name[0].keys() & by_name[1].keys()):
        x, y = by_name[0][name], by_name[1][name]
        only_x, only_y = shapes(x) - shapes(y), shapes(y) - shapes(x)
        if only_x or only_y:
            said.append(
                f"{name}: shapes only derived, by layer: "
                f"{dict(sorted(Counter(k[0] for k in only_x.elements()).items()))}; "
                f"only stated: "
                f"{dict(sorted(Counter(k[0] for k in only_y.elements()).items()))}"
            )
        pins_differ = sum(((pins(x) - pins(y)) + (pins(y) - pins(x))).values())
        if pins_differ:
            said.append(f"{name}: {pins_differ} pins differ")
        moved = sum(
            ((placements(x) - placements(y)) + (placements(y) - placements(x))).values()
        )
        if moved:
            said.append(f"{name}: {moved} placements differ")
    return "; ".join(said) or "no shape, pin or placement differs, other data does"
