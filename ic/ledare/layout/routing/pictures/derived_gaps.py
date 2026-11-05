"""For tests that rows with derived gaps draw the cells that they draw
stated (decisions/authored_routing.md, "A gap between native rows is
pinned, or at least a value, ..."): the gaps between a layout's rows as a
lowering placed them (`placed`); its `place_rows` or `place_frames` given
them pinned, each a number of nm (`stated`), so that a test draws the
layout again at them; and what the two drawings differ in (`compared`).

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
from unittest import mock

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.rows.native import Align, Frame, Gap, Native, NativeRows


@dataclass(frozen=True)
class Gaps:
    """The gaps between a layout's rows as placed, in nm: between each
    frame's rows, frame by frame, top to bottom, and between the frames,
    left to right (None where one frame is placed, by `place_rows`); and
    whether the layout lets any of them widen."""

    rows: tuple[tuple[int, ...], ...]
    frames: tuple[int, ...] | None
    free: bool


def placed(native: NativeRows) -> Gaps:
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


@contextmanager
def stated(pinned: Gaps) -> Iterator[list[str]]:
    """The layout's `place_rows`, or `place_frames`, given ``pinned``,
    each a number of nm; it yields what each call that it changed placed,
    for the test to check that it changed the layout's one call."""
    changed: list[str] = []
    place_rows = Layout.place_rows
    place_frames = Layout.place_frames

    def rows(
        layout: Layout,
        *native: Native,
        gaps: Sequence[Gap] = (),
        rail_widths: Mapping[str, int] | None = None,
    ) -> NativeRows:
        if pinned.frames is None and len(native) == len(pinned.rows[0]) + 1:
            changed.append(f"place_rows of {len(native)} rows")
            gaps = pinned.rows[0]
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
            native = tuple(
                replace(f, gaps=between)
                for f, between in zip(native, pinned.rows, strict=True)
            )
            gaps = pinned.frames
        return place_frames(
            layout, *native, gaps=gaps, align=align, rail_widths=rail_widths
        )

    with (
        mock.patch.object(Layout, "place_rows", rows),
        mock.patch.object(Layout, "place_frames", frames),
    ):
        yield changed


@dataclass(frozen=True)
class Compared:
    """Two drawings of a layout, at its derived gaps and at them stated:
    whether their cells and the orders that `draw` completed are the same,
    the gaps where each placed its rows, and, where the cells differ, how
    (`unlike`)."""

    same_cells: bool
    same_completed: bool
    derived_gaps: Gaps
    stated_gaps: Gaps
    unlike: str


def compared(derived: Layout, pinned: Layout, pdk: str) -> Compared:
    """``derived`` against ``pinned``, the layout drawn again with
    ``derived``'s gaps stated, on ``pdk``."""
    a, b = derived.native_rows, pinned.native_rows
    assert a is not None and b is not None
    cells_a, cells_b = derived.cell.library(pdk), pinned.cell.library(pdk)
    same = cells_a.SerializeToString(deterministic=True) == cells_b.SerializeToString(
        deterministic=True
    )
    return Compared(
        same,
        tuple(derived.completed) == tuple(pinned.completed),
        placed(a),
        placed(b),
        "" if same else unlike(cells_a, cells_b),
    )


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
