"""What the lowering does with the frames' cases on Stick (frames_*.stk), as
the pictures' frames_test's LowerTest and FreeGapsTest hold its pictures of
frames side by side (stick_blocks.md, 7e5): each row kept within its frame
as the frames are placed again, aligned, as far apart as the lowering
derives or the rules ask; a run between two frames' rails holding them at
one height; the room that a failed lowering needs between the frames; a
frame's rows kept clear and checked on their own; the frames abutting
their neighbours; the room of two gaps of one frame held equal, and held
equal only within a frame; named rows held as the bottom rows are; pinned
gaps between frames held, off the grid too; the frames placed again with a
gap between each two; the error naming only the pinned gaps that need
room; and the room said by the diagram's statement that pins a gap too
narrow, at its line, and a gap below 0 between frames refused at its
statement (stick_blocks.md, 6d).

Usage: frames_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from ledare.layout.errors import LayoutError
from ledare.layout.layout import NativeRows, alike, clear
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowered import objects_of, room
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows import facing
from ledare.layout.rows import testing as rows_testing
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_messages import message_of
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import (
    Drawing,
    Placing,
    drawn,
    prepared,
    variant,
)
from ledare.layout.stick.diagram import DiagramError
from ledare.layout.stick.expansion import expansion_pb2
from tools.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")

# The cases whose gaps between the frames the lowering derives: every gap
# `auto`, or, of BOTTOM's frames, at least as stated.
_FREE = ("top gaps=auto", "bottom gaps=at_least_2500_1000", "wide gaps=auto")

# The gaps that the lowering derives between each case's frames, left to
# right, and between each frame's rows, frame by frame, on each PDK, in its
# one solve with the frames' places (decisions/routing.md, "Frames side by
# side are placed in the one solve, ...").
DERIVED = {
    ("top gaps=auto", "gf180mcuD"): (
        (2260, 1630),
        (1115, 2655, 900, 965, 4360, 900, 1200),
    ),
    ("top gaps=auto", "sky130A"): (
        (1620, 1515),
        (920, 6170, 565, 565, 7525, 565, 1200),
    ),
    ("bottom gaps=at_least_2500_1000", "gf180mcuD"): (
        (2500, 1610),
        (900, 2530, 1970, 900, 3325, 965, 1200),
    ),
    ("bottom gaps=at_least_2500_1000", "sky130A"): (
        (2500, 2130),
        (565, 1965, 565, 565, 560, 845, 1200),
    ),
    ("wide gaps=auto", "gf180mcuD"): (
        (2260, 650),
        (1115, 3655, 900, 965, 5360, 900, 1200),
    ),
    ("wide gaps=auto", "sky130A"): (
        (1620, 960),
        (920, 7170, 565, 565, 8525, 565, 1200),
    ),
    ("level gaps=auto", "gf180mcuD"): (
        (2260, 1630),
        (965, 2060, 4520, 965, 3615, 965, 1200),
    ),
    ("level gaps=auto", "sky130A"): (
        (1620, 1515),
        (920, 1610, 3565, 565, 2965, 565, 1200),
    ),
}

# The gaps between TOP's and BOTTOM's frames and rows at composition.md's
# step 5's pinned gaps between the frames, 2000 and 2500 nm: the rules set
# the first on gf180mcuD, 2260 nm; the rows' are as the lowering derives
# them there.
PINNED = {
    ("top gaps=2000_2500", "gf180mcuD"): (
        (2260, 2500),
        (1115, 2655, 900, 965, 4360, 900, 1200),
    ),
    ("top gaps=2000_2500", "sky130A"): (
        (2000, 2500),
        (920, 6170, 565, 565, 7525, 565, 1200),
    ),
    ("bottom gaps=2000_2500", "gf180mcuD"): (
        (2260, 2500),
        (900, 6305, 965, 1490, 6095, 965, 1200),
    ),
    ("bottom gaps=2000_2500", "sky130A"): (
        (2000, 2500),
        (565, 1255, 565, 565, 370, 645, 1200),
    ),
}


def _gaps(native: NativeRows) -> tuple[tuple[int, ...], tuple[int, ...]]:
    """The gaps between ``native``'s frames, left to right, and between
    each frame's rows, frame by frame, as placed."""
    envelopes = [f.envelope for f in native.frames]
    return (
        tuple(b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:], strict=False)),
        tuple(
            native.rows[u].envelope.y0 - native.rows[v].envelope.y1
            for u, v in native.adjacent
        ),
    )


def _between(*gaps: int | None) -> Placing:
    """The gaps between the frames stated as ``gaps``, left to right: each
    pinned at its nm, or None, `auto`."""

    def placing(declared: Declarations) -> None:
        del declared.gaps[:]
        for gap in gaps:
            if gap is None:
                declared.gaps.add(at_least=0)
            else:
                declared.gaps.add(nm=gap)

    return placing


def _pinned(frames: Sequence[int], rows: Sequence[Sequence[int]]) -> Placing:
    """Every gap pinned: ``frames`` between the frames, and ``rows`` each
    frame's between its rows, frame by frame."""

    def placing(declared: Declarations) -> None:
        _between(*frames)(declared)
        for frame, gaps in zip(declared.frames, rows, strict=True):
            del frame.gaps[:]
            for gap in gaps:
                frame.gaps.add(nm=gap)

    return placing


def _frame(native: NativeRows, name: str, dx: int = 0) -> NativeRows:
    """The frame ``name`` of ``native``, as a placement of its own, moved
    ``dx`` across."""
    placed = next(f for f in native.frames if f.name == name)
    rows = tuple(r for r in native.rows if r.frame == name)
    own = replace(native, rows=rows, shapes=placed.shapes)
    return rows_testing.shifted(own, dx, 0)


def _between_frames(expanded: expansion_pb2.Expanded) -> None:
    """WIDE's routing with what stands between its second stage and its
    compensation, as the picture's O's via did (`_RIGHT_OF_THE_RAIL`): the
    out column, which stands right of the second stage's rows, 2 um wide,
    and its via at the capacitor's strap, o_cc, ordered left of the
    compensation's rows."""
    for row in ("row.cc", "row.rz"):
        expanded.graph.orders.add(
            direction=graph_pb2.SpatialOrder.LEFT_TO_RIGHT,
            items=["o_cc", row],
            name=f"o_cc.{row}",
            label=f"o_cc left of {row}",
        )
    for segment in expanded.graph.segments:
        if segment.name.startswith("out_pin/"):
            segment.width = 2000


def _wide(placing: Placing | None = None) -> Drawing:
    """WIDE drawn on gf180mcuD with what stands between its frames
    (`_between_frames`), its declarations as ``placing`` changes them."""
    return drawn(
        "frames",
        "wide gaps=auto",
        "gf180mcuD",
        change=_between_frames,
        placing=placing,
    )


def _refused(placing: Placing) -> ConstraintError:
    """`_wide` with ``placing``, which the lowering refuses: its error."""
    try:
        _wide(placing)
    except ConstraintError as error:
        return error
    raise AssertionError("wide drew")


class LowerTest(unittest.TestCase):
    def test_every_rows_x_is_kept_within_its_frame(self) -> None:
        # The lowering widens the frames' rows and the gaps between them:
        # each frame is placed again, its rows' x within it as placed, the
        # frames aligned and as far apart as the lowering derives (DERIVED)
        # or as the rules ask, the gaps kept as stated, and what lands on a
        # row moves with it.
        for name in (*_FREE, "level gaps=auto"):
            for pdk in _PDKS:
                with self.subTest(name=name, pdk=pdk):
                    drawing = drawn("frames", name, pdk)
                    native, after = drawing.first, drawing.rows
                    self.assertIsNot(after, native)
                    self.assertEqual(_gaps(after), DERIVED[(name, pdk)])
                    self.assertEqual(after.frame_gaps, native.frame_gaps)
                    self.assertEqual(after.frames_free, (True, True))
                    self.assertIn(
                        f"gaps between them (nm): {DERIVED[(name, pdk)][0]}, "
                        f"stated as {native.frame_gaps}",
                        after.description,
                    )
                    for before, now in zip(native.rows, after.rows, strict=True):
                        frame = next(f for f in native.frames if f.name == before.frame)
                        moved = next(f for f in after.frames if f.name == now.frame)
                        self.assertEqual(
                            before.active.x0 - frame.offset,
                            now.active.x0 - moved.offset,
                        )
                    self.assertGreater(sum(_gaps(after)[1]), sum(_gaps(native)[1]))
                    top = after.align == "top"
                    rows = {r.declaration.name: r for r in after.rows}
                    aligned = {
                        rows[f.rows[0]].envelope.y1
                        if top
                        else rows[f.rows[-1]].envelope.y0
                        for f in after.frames
                    }
                    self.assertEqual(len(aligned), 1)
                    envelopes = [f.envelope for f in after.frames]
                    for gap, (a, b) in zip(
                        after.frame_gaps, zip(envelopes, envelopes[1:], strict=False)
                    ):
                        least = gap if isinstance(gap, int) else gap.nm
                        self.assertGreaterEqual(b.x0 - a.x1, least)
                    # The routing drew its vias on the rows as placed again:
                    # the access to the first stage's input lands on its gate.
                    (gate,) = [
                        after.pins[c.name]
                        for c in rows["input"].contacts
                        if c.kind == "gate"
                    ]
                    x, _ = drawing.points()["t_inp.inp/input.inp.gate.0.via"]
                    self.assertTrue(gate.rect.x0 <= x <= gate.rect.x1)

    def test_a_run_between_two_frames_rails_holds_them_at_one_height(
        self,
    ) -> None:
        # LEVEL: TOP's frames, aligned at their tops, the stages' ground
        # rails strapped by a run between them. As placed, the second
        # stage's stands 2 um lower. The lowering keeps the strap's ends
        # within their rails, so it widens the first stage's gaps until the
        # two stand at one height, the alignment's top rails still level.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = drawn("frames", "level gaps=auto", pdk)

                def middles(rows: NativeRows) -> dict[str, int]:
                    return {
                        r.declaration.name: r.rail.shape.rect.cy
                        for r in rows.rows
                        if r.rail is not None
                    }

                before = middles(drawing.first)
                self.assertGreater(before["ground"], before["ground2"])
                after = middles(drawing.rows)
                self.assertEqual(after["ground"], after["ground2"])
                self.assertEqual(after["power"], after["power2"])

    def test_the_error_gives_the_room_between_the_frames(self) -> None:
        # WIDE's second gap pinned at 0, where the rules let the frames
        # stand at 650 nm, too narrow for the routing between them
        # (`_between_frames`), which the lowering widens to 1850 nm when it
        # is free: the error, its room counting the orders that the failed
        # lowering stated, names that gap, pinned, beside the rows' gaps
        # that the routing needs, and says how to state them.
        self.assertEqual(_gaps(_wide().rows)[0], (2260, 1850))
        error = _refused(_between(2260, 0))
        found = error.room
        assert found is not None and found.gaps is not None
        self.assertTrue(found.framed)
        self.assertFalse(found.widens)
        ((first, second),) = [
            (g.left, g.right) for g in found.frames if g.least > g.placed
        ]
        self.assertEqual((first, second), ("second", "compensation"))
        (gap,) = [g for g in found.frames if g.right == "compensation"]
        message = str(error)
        self.assertIn(
            f"frames second to compensation {gap.least} nm (placed {gap.placed}, "
            "pinned)",
            message,
        )
        self.assertRegex(
            message,
            r"Layout\.place_frames's gaps=\[\d+, \d+\] nm, left to right, and the "
            r"frames' own, top to bottom: first's gaps=\[\d+, \d+, \d+\]; "
            r"second's gaps=\[\d+, \d+, \d+\]; compensation's gaps=\[\d+\] nm\.",
        )
        # Stated so, every gap pinned where the room puts it, the rows' and
        # the frames', the frames hold the routing, each gap where stated;
        # the compensation a grid step nearer, they don't.
        _, native, _ = prepared("frames", "wide gaps=auto", "gf180mcuD")
        rows = [
            [g.least for g in found.gaps if g.frame == f.name] for f in native.frames
        ]
        frames = [g.least for g in found.frames]
        self.assertEqual(frames, [2260, 1850])
        drawing = _wide(_pinned(frames, rows))
        self.assertEqual(
            _gaps(drawing.rows), (tuple(frames), tuple(g for r in rows for g in r))
        )
        nearer = [frames[0], frames[1] - drawing.layout.tech.grid]
        with self.assertRaises(ConstraintError):
            _wide(_pinned(nearer, rows))

    def test_a_frames_rows_are_kept_clear_and_checked_on_their_own(self) -> None:
        # finish finds each frame's rows among its own shapes, its dummies
        # and the rows that a statement keeps clear; a statement keeps rows
        # of one frame clear.
        layout, _, _ = prepared("frames", "top gaps=auto", "gf180mcuD")
        with self.assertRaisesRegex(
            LayoutError, "no row named source; the rows are power, load, input"
        ):
            layout.state(clear("input", "source"))
        with self.assertRaisesRegex(
            LayoutError, "no row named nosuch; the rows are power, load, input, ground"
        ):
            layout.state(clear("nosuch", "load"))

        def cleared(expanded: expansion_pb2.Expanded) -> None:
            expanded.statements.extend(
                message_of(s) for s in (clear("input"), clear("driver"))
            )

        drawing = drawn("frames", "top gaps=auto", "gf180mcuD", change=cleared)
        self.assertIn(clear("driver"), drawing.layout._stated)

    def test_frames_abut_their_neighbours_at_their_edges(self) -> None:
        # The cell's left edge, which inp's run reaches, beyond the first
        # frame's shapes by their margins, and its top, beyond the tops of
        # every frame's: the cell, abutting its neighbour on the left,
        # finishes.
        def abutting(expanded: expansion_pb2.Expanded) -> None:
            expanded.abut.append("left")

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                drawing = drawn("frames", "top gaps=auto", pdk, change=abutting)
                (inp,) = [p for p in drawing.layout.cell.pins if p.net == "inp"]
                self.assertEqual(inp.rect.x0, drawing.layout.cell.bbox.x0)


class FreeGapsTest(unittest.TestCase):
    def test_frames_are_placed_again_by_the_rules_at_their_new_heights(
        self,
    ) -> None:
        # WIDE's second stage, as placed first, faces only the capacitor;
        # widened, its lower rows face the wide resistor below it, which
        # the rules keep further from them. The solve stands the frames
        # apart by the rules at those heights, further than the room of the
        # rows as placed: none broken. On sky130A the rules ask as much,
        # 960 nm, of the frames as first placed, so the gap stays.
        for pdk in ("gf180mcuD",):
            with self.subTest(pdk=pdk):
                layout, native, graph = prepared("frames", "wide gaps=auto", pdk)
                found = room(layout.snapshot(), graph, native.pins, objects_of(native))
                assert found is not None
                after = drawn("frames", "wide gaps=auto", pdk).rows
                (_, before), _ = _gaps(native)
                (_, gap), _ = _gaps(after)
                self.assertLess(found.frames[1].least, gap)
                self.assertLess(before, gap)
                tech = layout.tech
                left = [_frame(after, "first"), _frame(after, "second")]
                self.assertEqual(
                    facing.clearance(tech, left, _frame(after, "compensation")), 0
                )

                def faces(placed: NativeRows) -> bool:
                    # The second stage's lowest row within the resistor's
                    # clearance of its envelope, across y.
                    rows = {r.declaration.name: r for r in placed.rows}
                    resistor = rows["rz"]
                    lowest = rows["ground2"].envelope
                    return lowest.y0 < resistor.envelope.y1 + resistor.clearance

                self.assertFalse(faces(native))
                self.assertTrue(faces(after))

    def test_a_frames_room_holds_gaps_of_a_frame_equal(self) -> None:
        # WIDE's room for the rows as placed, of two gaps of one frame that
        # it gives apart, and with those two held equal (`alike`, as the
        # expansion states a frame's gaps that a symmetry keeps images):
        # equal, and the gaps between the frames still found.
        layout, native, graph = prepared("frames", "wide gaps=auto", "gf180mcuD")
        given = (graph, native.pins, objects_of(native))
        alone = room(layout.snapshot(), *given)
        assert alone is not None and alone.gaps is not None
        apart = [
            (i, j)
            for i, a in enumerate(alone.gaps)
            for j, b in enumerate(alone.gaps)
            if i < j and a.frame == b.frame and a.free and b.free and a.least != b.least
        ]
        self.assertTrue(apart)
        i, j = apart[0]
        gaps = [(g.upper, g.lower) for g in (alone.gaps[i], alone.gaps[j])]
        layout.state(alike(*gaps, why="the test's subject"))
        held = room(layout.snapshot(), *given)
        assert held is not None and held.gaps is not None
        self.assertEqual(held.gaps[i].least, held.gaps[j].least)
        self.assertEqual(len(held.frames), len(alone.frames))

    def test_gaps_held_equal_are_each_of_one_frame(self) -> None:
        # The last row of WIDE's first frame and the first of its second
        # stand next to each other in the rows' order, but no gap of one
        # frame is between them.
        layout, native, _ = prepared("frames", "wide gaps=auto", "gf180mcuD")
        first, second = native.frames[:2]
        last = [r for r in native.rows if r.frame == first.name][-1]
        top = next(r for r in native.rows if r.frame == second.name)
        upper, lower = native.adjacent[0]
        gap = (native.rows[upper].declaration.name, native.rows[lower].declaration.name)
        across = (last.declaration.name, top.declaration.name)
        with self.assertRaisesRegex(
            LayoutError, "aren't two adjacent rows of one frame"
        ):
            layout.state(alike(gap, across, why="the test's subject"))

    def test_named_rows_are_held_as_the_bottom_rows_are(self) -> None:
        # MIRRORED's frames aligned at their taps' rails, each its frame's
        # bottom row and as tall as the other, draw as aligned at their
        # bottoms: the lowering holds the named rows where they stand, as
        # it holds the bottom rows, and widens the gaps above them.
        def named(declared: Declarations) -> None:
            declared.align.Clear()
            for name in ("ground", "ground2"):
                declared.align.tuple.items.add(str=name)

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                cells = []
                for placing in (None, named):
                    drawing = drawn(
                        "frames", "mirrored gaps=auto", pdk, placing=placing
                    )
                    self.assertNotEqual(_gaps(drawing.rows), _gaps(drawing.first))
                    cells.append(
                        sorted(
                            (s.layer, s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1, s.net)
                            for s in drawing.layout.cell.shapes
                        )
                    )
                self.assertEqual(cells[0], cells[1])

    def test_a_pinned_gap_between_frames_holds(self) -> None:
        # Pinned, a gap is the stated least, or what the rules at the
        # frames' heights ask, while the free ones widen: TOP's stages 2000
        # nm apart at least, which the wells make 2260 on gf180mcuD, and the
        # compensation as far as the routing needs. And at composition.md's
        # step 5's pinned gaps, the frames and their rows draw as PINNED
        # says.
        drawing = drawn(
            "frames", "top gaps=auto", "gf180mcuD", placing=_between(2000, None)
        )
        self.assertEqual(drawing.first.frames_free, (False, True))
        self.assertEqual(_gaps(drawing.rows)[0], (2260, 1630))
        for (name, pdk), pinned in PINNED.items():
            with self.subTest(name=name, pdk=pdk):
                drawing = drawn("frames", name, pdk)
                self.assertEqual(drawing.first.frames_free, (False, False))
                self.assertEqual(_gaps(drawing.rows), pinned)

    def test_a_pinned_gap_off_the_grid_draws_where_placement_snaps_it(
        self,
    ) -> None:
        # TOP's stages pinned 2501 nm apart on a 5 nm grid, more than the
        # rules ask there: placement snaps the second's offset up, 2505 nm,
        # and the solve holds that one distance as the pinned gap's least
        # and its stated alternative.
        drawing = drawn(
            "frames", "top gaps=auto", "gf180mcuD", placing=_between(2501, None)
        )
        self.assertEqual(_gaps(drawing.first)[0][0], 2505)
        self.assertEqual(_gaps(drawing.rows)[0][0], 2505)

    def test_frames_are_placed_again_with_a_gap_between_them_each(self) -> None:
        # Placed again, every gap between frames has its least, so that
        # none that the lowering may widen stands nearer than the room
        # found: refused without them.
        layout, native, _ = prepared("frames", "top gaps=auto", "gf180mcuD")
        _, rows = _gaps(native)
        with self.assertRaisesRegex(
            LayoutError,
            "the frames are placed again with 0 gaps between them, where they have 2",
        ):
            layout._widened(rows)

    def test_frames_placed_again_stand_as_the_rules_ask_at_their_new_heights(
        self,
    ) -> None:
        # Pinned, a gap between frames is what the rules between them ask
        # at their heights, where that is more than stated: BOTTOM's frames,
        # aligned at their bottoms, pinned 0 nm apart, the second stage's
        # gap above its NMOS row widened by 4 um. Placed again, they stand
        # as the rules ask there, exactly: refused at the gaps stated, and
        # at the rules' gaps, placed so.
        layout, native, _ = prepared(
            "frames",
            "bottom gaps=at_least_2500_1000",
            "gf180mcuD",
            placing=_between(0, 0),
        )
        _, rows = _gaps(native)
        widened = [*rows[:4], rows[4] + 4000, *rows[5:]]
        apart = [0, 0]
        for k in range(2):
            try:
                again = layout._widened(widened, apart)
            except LayoutError as error:
                found = re.search(
                    r"placed again \d+ nm apart, .* ask exactly (\d+) nm", str(error)
                )
                assert found is not None, str(error)
                apart[k] = int(found.group(1))
                continue
            break
        else:
            again = layout._widened(widened, apart)
        self.assertGreater(apart[0] + apart[1], 0)
        self.assertEqual(_gaps(again)[0], tuple(apart))

    def test_the_error_names_only_the_pinned_gaps_that_need_room(self) -> None:
        # WIDE's second gap pinned too narrow for the routing between the
        # frames (`_between_frames`), the first free: the room holds the
        # pinned gap, so the lowering can't widen it, and the error names
        # it, pinned, and not the free one as pinned.
        error = _refused(_between(None, 0))
        found = error.room
        assert found is not None and found.gaps is not None
        self.assertFalse(found.widens)
        self.assertEqual([g.free for g in found.frames], [True, False])
        message = str(error)
        self.assertRegex(
            message, r"frames second to compensation \d+ nm \(placed 0, pinned\)"
        )
        self.assertNotRegex(
            message, r"frames first to second \d+ nm \(placed \d+, pinned\)"
        )


class GapStatementsTest(unittest.TestCase):
    def test_a_pinned_gap_too_narrow_is_said_by_its_statement(self) -> None:
        # TOP with its gaps pinned at 2000 and 1000 nm, as lowering.md's
        # example of frames pins them, on sky130A, where the rules stand the
        # second at 1375 nm, too narrow for out's column beside the
        # capacitor's plate (on gf180mcuD they stand it at 1630 nm, which
        # holds it): the error says the room by the diagram's statement that
        # pins it, at its line, with the least that the room finds and where
        # it stands placed, in place of Layout.place_frames' gaps, and the
        # rows' gaps that the lowering widens itself, which no statement
        # states, after it.
        text = fixture_goldens.diagram_text("frames_top.stk")
        statement = "exact_gap(second, compensation, 2500, when = pinned)"
        self.assertEqual(text.count(statement), 1)
        narrowed = statement.replace("2500", "1000")
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_top_narrow.stk",
                text.replace(statement, narrowed),
                Path(directory),
            )
            fixture = variant("frames", "top gaps=2000_2500", name)
            with self.assertRaises(ConstraintError) as raised:
                drawn("frames", "top gaps=2000_2500", "sky130A", fixture=fixture)
        found = raised.exception.room
        assert found is not None and found.gaps is not None
        (gap,) = [g for g in found.frames if g.least > g.placed]
        self.assertEqual(
            (gap.left, gap.right, gap.free), ("second", "compensation", False)
        )
        line = text[: text.index(statement)].count("\n") + 1
        said = str(raised.exception)
        self.assertIn(
            f"frames_top_narrow.stk:{line}:9: {narrowed}: {gap.least} nm at the least "
            f"(placed {gap.placed})\n        {narrowed},\n",
            said,
        )
        self.assertIn("The lowering widens the others itself, at the least: ", said)
        self.assertNotIn("Layout.place_frames", said)

    def test_a_gap_between_frames_below_0_is_refused_at_its_statement(self) -> None:
        # TOP with the gap between its first two frames pinned at -1 nm,
        # which the rows' crate refuses as it reads the request, before it
        # places a frame (rows/messages.rs, `declared`): at the statement's
        # line, in place_frames' words, as the drawing step's placement
        # names it.
        text = fixture_goldens.diagram_text("frames_top.stk")
        statement = "exact_gap(first, second, 2000, when = pinned)"
        self.assertEqual(text.count(statement), 1)
        with tempfile.TemporaryDirectory() as directory:
            name = fixture_goldens.written(
                "frames_top_negative.stk",
                text.replace(statement, statement.replace("2000", "-1")),
                Path(directory),
            )
            fixture = variant("frames", "top gaps=2000_2500", name)
            with self.assertRaises(DiagramError) as raised:
                drawn("frames", "top gaps=2000_2500", "gf180mcuD", fixture=fixture)
        self.assertEqual(raised.exception.stage, "placement")
        line = text[: text.index(statement)].count("\n") + 1
        self.assertIn(
            f"frames_top_negative.stk:{line}: place_frames: the gap between frames "
            "'first' and 'second' is -1; a gap between frames is a nonnegative "
            "whole number of nm",
            str(raised.exception),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
