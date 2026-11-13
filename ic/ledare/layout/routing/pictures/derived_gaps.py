"""For tests that rows with derived gaps draw the cells that they draw
stated (decisions/authored_routing.md, "A gap between native rows is
pinned, or at least a value, ..."): the gaps between a layout's rows as a
lowering placed them (`placed`); its `place_rows` or `place_frames` given
them pinned, each a number of nm (`stated`), so that a test draws the
layout again at them, and with them the ways of the vias' cuts that the
solve chose stated (`chosen`), `two_cuts` at each via that it chose two
cuts at and `single_cuts` at each that it chose one at, whole groups as
the solve chooses them, and the orders that it took, `order`; and what
the two drawings differ in (`compared`); the groups of vias whose
cuts the lowerings chose together (`grouped`), so that a test pins each
whole choice alone: a group's room, an order or a gap (`stated`'s
``only``); and what the lowerings found in their discovery problems
(`discovered`), which no statement of a gap changes.

derived_gaps_test.py here holds Ledare's picture fixtures to it, and
ic/framework_tests/derived_gaps_test.py the blocks' layouts, which
`//ic/ledare/...` doesn't run. They complement each other: an order that
`draw` kept from nearer rows moved a frames fixture's cells where no
block's moved, and one kept differently moved a block's where no
fixture's did.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Iterator, Mapping, Sequence
from contextlib import contextmanager
from dataclasses import dataclass, replace
from itertools import accumulate
from types import MappingProxyType
from typing import Any
from unittest import mock

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.layout import Layout, Ordered, TwoCuts, single_cuts, two_cuts
from ic.ledare.layout.routing.lowered import DrawnGraph
from ic.ledare.layout.routing.lowering import Discovery
from ic.ledare.layout.routing.lowering.rows import Rows
from ic.ledare.layout.routing.pictures import expansion
from ic.ledare.layout.rows.native import (
    Align,
    Frame,
    Gap,
    Native,
    NativeRows,
    at_least,
    auto,
)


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


# The reason of the statement of single cuts that pins the vias that the
# solve chose one cut at (`stated`), whose record in the cell, and the cuts
# of the vias that it names, `compared` leaves out.
CHOSEN = "the solve's choice"


def chosen(layout: Layout) -> dict[str, str]:
    """The ways of the vias' cuts that ``layout``'s solve chose
    (`Layout._cuts_chosen`), "x", "y" or "one", by via, but at the vias
    that the layout states itself (`two_cuts`, `single_cuts`'s ``at``),
    which it states again when drawn again: so a test that states them
    pins whole choices at the value that the solve chose, which keep
    every other choice (decisions/authored_routing.md, "The lowering's
    input, the IR and the statements, ...")."""
    own = {
        *(v for s in layout._stated if isinstance(s, TwoCuts) for v in s.at),
        *layout._single_vias(),
    }
    return {v: way for v, way in layout._cuts_chosen.items() if v not in own}


@contextmanager
def _discoveries() -> Iterator[list[Discovery]]:
    """What each lowering that `draw` makes within it found in its
    discovery problem, in the order drawn: read from the result that its
    `lower` returns (`DrawnGraph.discovery`)."""
    found: list[Discovery] = []
    lower = expansion.lower

    def lowering(*args: Any, **kwargs: Any) -> DrawnGraph:
        drawn = lower(*args, **kwargs)
        found.append(drawn.discovery)
        return drawn

    with mock.patch.object(expansion, "lower", lowering):
        yield found


@contextmanager
def grouped() -> Iterator[list[tuple[str, ...]]]:
    """The groups of vias whose cuts the lowerings drawn within it chose
    together, each a choice of the solve's, images or a crossing's coupled
    vias, or a via whose one cut's room the layout states, as their
    single-cut passes found them (`Discovery.groups`): each group once,
    its vias sorted, in the order found. The list is filled as it exits."""
    groups: list[tuple[str, ...]] = []
    with _discoveries() as found:
        yield groups
    for discovery in found:
        groups.extend(g for g in discovery.groups if g not in groups)


@contextmanager
def discovered() -> Iterator[list[tuple[str, object]]]:
    """What the lowerings drawn within it found in their discovery problems
    (decisions/authored_routing.md, "The lowering's input, the IR and the
    statements, ..."), in the order found (`Discovery.passes`): each pass's
    vias that the arrays' rule holds apart, the decide pass's ("arrays"),
    and its orders' candidates, the forced and those of two relations
    ("orders"). The list is filled as it exits."""
    said: list[tuple[str, object]] = []
    with _discoveries() as found:
        yield said
    for discovery in found:
        for f in discovery.passes:
            if f.clusters is not None:
                said.append(("arrays", f.clusters))
            if f.candidates is not None:
                said.append(("orders", f.candidates))


@contextmanager
def stated(
    pinned: Gaps,
    cuts: Mapping[str, str] = MappingProxyType({}),
    orders: Sequence[Ordered] = (),
    *,
    pin: bool = True,
    only: int | None = None,
    least: bool = False,
) -> Iterator[list[str]]:
    """The layout's `place_rows`, or `place_frames`, given ``pinned``,
    each a number of nm, and after it the vias' cuts as ``cuts`` gives
    them, by the way that the solve chose (`chosen`), stated so,
    `two_cuts` along each axis and `single_cuts` at the vias that it gives
    one cut, of every net but those that the layout keeps single whole,
    and ``orders``, those that it took
    (`Layout._orders_chosen`), stated (`order`); without ``pin``, the call
    that ``pinned`` matches keeps the gaps that the layout gives it, and
    only the cuts and orders are stated, as a block that states its rooms
    does; with ``only``, the gap at that place among the gaps, the rows'
    frame by frame and then the frames' (`NativeRows.free` and
    ``frames_free``), is pinned alone, every other as the layout gives
    it; with ``least``, each gap that it pins is stated at least its value
    (`at_least`) rather than pinned. It yields what each call that it
    changed placed, for the test to check that it changed the layout's one
    call."""
    changed: list[str] = []
    place_rows = Layout.place_rows
    place_frames = Layout.place_frames

    def stating(layout: Layout) -> None:
        for axis in ("x", "y"):
            vias = tuple(sorted(v for v, way in cuts.items() if way == axis))
            if vias:
                layout.state(two_cuts(vias, along=axis))
        ones = tuple(sorted(v for v, way in cuts.items() if way == "one"))
        if ones:
            nets = set(layout.schematic.module.netlist.nets) - layout._single_nets()
            layout.state(single_cuts(tuple(sorted(nets)), at=ones, why=CHOSEN))
        if orders:
            layout.state(*orders)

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
    no order that the derived one didn't (``same_orders``: rows held where
    the solve put them prove some pairs apart that rows free to move
    don't, which then need no order); the gaps where each placed its rows,
    and, where the cells differ, how (`unlike`)."""

    same_cells: bool
    same_orders: bool
    derived_gaps: Gaps
    stated_gaps: Gaps
    unlike: str


def compared(derived: Layout, pinned: Layout, pdk: str) -> Compared:
    """``derived`` against ``pinned``, the layout drawn again with
    ``derived``'s gaps stated, on ``pdk``, their cells but for what
    `stated`'s statement of single cuts records in them (`_unstated`)."""
    a, b = derived.native_rows, pinned.native_rows
    assert a is not None and b is not None
    cells_a = _unstated(derived.cell.library(pdk))
    cells_b = _unstated(pinned.cell.library(pdk))
    same = cells_a.SerializeToString(deterministic=True) == cells_b.SerializeToString(
        deterministic=True
    )
    return Compared(
        same,
        set(pinned.completed) <= set(derived.completed),
        placed(a),
        placed(b),
        "" if same else unlike(cells_a, cells_b),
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
