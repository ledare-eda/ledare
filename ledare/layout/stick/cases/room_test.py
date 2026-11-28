"""A lowering on native rows that can't hold says what room between the
rows its constraints need (lowering.md, "When constraints contradict"): the
least gaps at which they hold, every row's order and x kept, or that no
gaps would; and where the layout lets the gaps widen, it places the rows
again there. On Ledare's cases on Stick, as the pictures' room_test holds
the pictures (stick_blocks.md, 7e5): the landings' `track` case
(landings_track.stk), whose tracks need room between its rows, with its
gaps as a test states them; that case between two tap rows of vss, its
upper row's transistor's fingers 4 um wide (landings_track_between_taps.stk,
`tall_between_taps`); and the crossings' `quad`, its gaps free, on a PDK
whose latch-up distance steps.

The cases that draw a case and read what it drew, or its refusal, draw it by
the drawing program, the case's rows' declarations and its `Expanded`
edited between the steps (`Fixture.edited`, `TestEdits`), and read the
refusal's record, the lowering's failure, the limits and the room apart
(`diagram.DrawingRefused`, draw_failure.proto). Those that lower the case
through routing/lowered.py on a Python `Layout`, or patch lowered.py, test
lowered.py and the Python's `Layout`, and stay on them until step 17 deletes
them (proposals/layout_in_rust.md, step 8's follow-ups, "The tests of the
Python drawing's own state"), as draw_test holds the drawing program's own
room against lowered.py's, of every result of the room's request.

Usage: room_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import copy
import dataclasses
import math
import shutil
import sys
import tempfile
import traceback
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path
from unittest import mock

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    Ordered,
    Stated,
    auto,
    no_end_pads,
    single_cuts,
)
from ledare.layout.routing import derived_gaps, lowered
from ledare.layout.routing import graph as core
from ledare.layout.routing.lowered import apply_lowering, lower, objects_of
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.lowering.failures import Limit, OpenChoices, Spent
from ledare.layout.routing.lowering.metric import ConstraintError, RowGap, WorkLimit
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRow
from ledare.layout.rows.taps import taps as tap_distance
from ledare.layout.statements_messages import message_of
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.case_drawing import (
    Change,
    Drawing,
    Placing,
    case,
    drawn,
    prepared,
    variant,
)
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.edited_steps import TestEdits
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.signoff import measuring
from tools.python import sharded_unittest

_PDKS = ("gf180mcuD", "sky130A")

# The least gaps that the track case draws in, between the upper row and
# the tail and between the tail and vss's tap, in nm, as the room of its
# rows placed as near as the rules let them reports them.
_LEAST = {"gf180mcuD": (375, 425), "sky130A": (400, 405)}
# The gaps that the lowering places the rows at where they are free, as
# the solve decides the cuts and the gaps together.
_AUTO = {"gf180mcuD": (635, 685), "sky130A": (560, 405)}


def _at(*gaps: int | None) -> Placing:
    """The rows' gaps stated as ``gaps``, top to bottom: each pinned at its
    nm, or None, `auto`."""

    def placing(declared: Declarations) -> None:
        (frame,) = declared.frames
        del frame.gaps[:]
        for gap in gaps:
            if gap is None:
                frame.gaps.add(at_least=0)
            else:
                frame.gaps.add(nm=gap)

    return placing


def _free(count: int, least: dict[int, int] | None = None) -> Placing:
    """``count`` gaps, each at least 0, or at least ``least``'s nm at its
    index."""

    def placing(declared: Declarations) -> None:
        (frame,) = declared.frames
        del frame.gaps[:]
        for i in range(count):
            frame.gaps.add(at_least=(least or {}).get(i, 0))

    return placing


# The rooms of the end pads move what the tests of the track case measure,
# which is not their subject (decisions/routing.md, "The lowering keeps the
# room of the end pad ..."): with them, the room of its rows placed at
# their least offers gaps at which an order that its solve completes there
# keeps a via's end pad's room that the room didn't count.
_QUIET = no_end_pads(why="the test's subject isn't the rooms")


def _stating(*statements: Stated) -> Change:
    """The expansion with ``statements`` stated besides its own."""

    def change(expanded: expansion_pb2.Expanded) -> None:
        expanded.statements.extend(message_of(s) for s in statements)

    return change


def _edits(change: Change | None = None, placing: Placing | None = None) -> TestEdits:
    """A case's expansion changed by ``change`` and its rows' declarations
    by ``placing``, as the drawing program's data edited between the steps
    (`TestEdits`)."""

    def declarations(declared: Declarations) -> Declarations:
        assert placing is not None
        placing(declared)
        return declared

    def expanded(found: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
        assert change is not None
        change(found)
        return found

    return TestEdits(
        declarations=declarations if placing is not None else None,
        expanded=expanded if change is not None else None,
    )


def _program(
    family: str,
    name: str,
    pdk: str,
    change: Change | None = None,
    placing: Placing | None = None,
    on: pdks.Pdk | None = None,
    fixture: fixture_goldens.Fixture | None = None,
    limits: Limits | None = None,
) -> diagram.DrawnLayout:
    """The case ``name`` of ``family``, or ``fixture``, drawn on ``pdk`` by
    the drawing program, as case_drawing's `drawn` draws it by the Python's
    step, with what ``change`` changes of its expansion and ``placing`` of
    its rows' declarations (`_edits`), on ``on`` where given, its lowering
    at ``limits`` where given: a DrawingRefused where it is refused."""
    found = fixture or case(family, name)
    return found.edited(pdk, _edits(change, placing), on=on, limits=limits)


def _track(
    pdk: str,
    gaps: Sequence[int | None],
    on: pdks.Pdk | None = None,
    limits: Limits | None = None,
) -> diagram.DrawnLayout:
    """The track case drawn on ``pdk`` at ``gaps`` by the drawing program,
    its end pads' rooms released (`_QUIET`), on ``on`` and at ``limits``
    where given."""
    return _program(
        "landings",
        "track",
        pdk,
        change=_stating(_QUIET),
        placing=_at(*gaps),
        on=on,
        limits=limits,
    )


def _prepared(
    pdk: str, gaps: Sequence[int | None]
) -> tuple[Layout, NativeRows, core.Graph]:
    """The track case on ``pdk`` at ``gaps`` as the drawing step has it
    before it lowers (`prepared`), its end pads' rooms released."""
    layout, native, graph = prepared("landings", "track", pdk, placing=_at(*gaps))
    layout.state(_QUIET)
    return layout, native, graph


def _refused(
    test: unittest.TestCase,
    pdk: str,
    gaps: Sequence[int | None],
    on: pdks.Pdk | None = None,
) -> diagram.DrawingRefused:
    """The drawing program's refusal of the track case at ``gaps``, a
    conflict of the lowering's, whose record holds it (`_track`)."""
    with test.assertRaises(diagram.DrawingRefused) as caught:
        _track(pdk, gaps, on)
    test.assertIsInstance(caught.exception.lowering, ConstraintError)
    return caught.exception


def _limit(placed: str) -> WorkLimit:
    """A budget met by the room's pass, which left open the choice of the
    vias' cuts of `placed`'s group, none where it is "", so that its words
    name `placed` (`OpenChoices.rooms`)."""
    return WorkLimit.of(
        "room",
        "",
        Limit("budget", 2.0),
        (Spent("solve", 1, 2.0),),
        OpenChoices(rooms=(placed,) if placed else ()),
    )


def _layerless(native: NativeRows) -> dict[str, Object]:
    """The rows' objects as this test lowers them, each standing for every
    layer (`lowered.objects_of`, its layers dropped)."""
    return {
        name: dataclasses.replace(o, layers=())
        for name, o in objects_of(native).items()
    }


def _gaps(native: NativeRows) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, as placed."""
    return tuple(
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:], strict=False)
    )


def _staged(
    pdk: str,
    gaps: Sequence[int | None],
    before: Callable[[Layout], None] | None = None,
    stick: diagram.Diagram | None = None,
) -> tuple[Layout, NativeRows, expansion_pb2.Expanded, Callable[[], None]]:
    """The track case on ``pdk`` at ``gaps``, as the drawing step has it
    before it draws, ``before`` done to its layout before its rows are
    placed: the layout, the rows, the expansion, its end pads' rooms
    released, and a call that draws it (`diagram.draw`), from ``stick`` where
    given, else from the case's diagram."""
    fixture = case("landings", "track")
    steps = fixture.steps(pdk)
    declared = Declarations()
    declared.CopyFrom(steps.declared)
    _at(*gaps)(declared)
    layout = Layout(fixture.block(pdk), fixture.pdk(pdk))
    if before is not None:
        before(layout)
    parameters = fixture.on(pdk)
    native = diagram.place(
        layout, parameters, declared, steps.statements, fixture.label()
    )
    expanded = expansion_pb2.Expanded()
    expanded.CopyFrom(steps.expanded)
    _stating(_QUIET)(expanded)

    def draw() -> None:
        diagram.draw(layout, parameters, native, expanded, stick or fixture.stick())

    return layout, native, expanded, draw


def _limited(pdk: pdks.Pdk, limit: int) -> pdks.Pdk:
    """`pdk` with a latch-up distance of `limit` nm for its core devices."""
    descriptor = copy.deepcopy(pdk.descriptor)
    rules = descriptor.signoff.tap_distance.limits.rules
    del rules[:]
    rules.add(device_class="core").steps.add(distance_nm=limit)
    return dataclasses.replace(pdk, descriptor=descriptor)


def _stepped(pdk: pdks.Pdk, low: int, high: int, space: int) -> pdks.Pdk:
    """`pdk` with a latch-up distance for its core devices of `low` nm, and
    of `high` where n-diffusion within 50 um of a transistor's diffusion
    stands `space` nm or more from an n-well."""
    descriptor = copy.deepcopy(pdk.descriptor)
    rules = descriptor.signoff.tap_distance.limits.rules
    del rules[:]
    rule = rules.add(device_class="core", well_space_within_nm=50_000)
    rule.steps.add(distance_nm=low)
    rule.steps.add(well_space_nm=space, distance_nm=high)
    return dataclasses.replace(pdk, descriptor=descriptor)


class RoomTest(unittest.TestCase):
    def test_a_cases_failure_names_the_limits_of_its_lowering(self) -> None:
        # The rows placed as near as the rules let them, where the tracks
        # have no room: the drawing program refuses the lowering's conflict,
        # located in the diagram's places, and its record names the limits
        # that the request was solved at (draw_failure.proto): a build's, 10
        # units and 100,000 conflicts a solve and 110 a metric, where the
        # program is given none of its flags of the lowering's limits, and
        # those that a tool gives, where given, at which the lowering's
        # program then solves. A record that dropped them would name none,
        # and a program that didn't pass them on a build's.
        error = _refused(self, "gf180mcuD", (0, 0))
        self.assertEqual(error.limits, Limits(10.0, 100_000, 110.0))
        given = Limits(20.0, 200_000, 220.0)
        with self.assertRaises(diagram.DrawingRefused) as caught:
            _track("gf180mcuD", (0, 0), limits=given)
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(caught.exception.limits, given)

    def test_rows_too_near_report_the_least_gaps_that_fit(self) -> None:
        # Placed as near as the rules let them, the rows leave the tracks
        # no room; the error gives the least gaps that the constraints
        # need, as placed, which the case then draws in.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                error = _refused(self, pdk, (0, 0))
                assert error.room is not None and error.room.gaps is not None
                _, native, _ = _prepared(pdk, (0, 0))
                upper, tail, taps = native.rows
                placed = (
                    upper.envelope.y0 - tail.envelope.y1,
                    tail.envelope.y0 - taps.envelope.y1,
                )
                least = _LEAST[pdk]
                self.assertEqual(
                    error.room.gaps,
                    (
                        RowGap("upper", "tail", placed[0], least[0]),
                        RowGap("tail", "taps", placed[1], least[1]),
                    ),
                )
                self.assertTrue(
                    str(error).endswith(
                        "\nMore room between the rows would let them all hold, at "
                        f"the least upper to tail {least[0]} nm (placed {placed[0]}) "
                        f"and tail to taps {least[1]} nm (placed {placed[1]}): "
                        f"Layout.place_rows's gaps=[{least[0]}, {least[1]}] nm, top "
                        "to bottom."
                    ),
                    str(error),
                )
                _track(pdk, least)

    def test_a_failed_lowering_leaves_the_layout_as_given(self) -> None:
        # The track case on rows pinned too near: the lowering stages the
        # rows and its drawing on its snapshot, and its failure leaves the
        # layout as it was given: its statements, its rows, its shapes and
        # its fill's mark. What the room's request reads of the failed
        # lowering stays on the error. The case states nothing, so this
        # lowers as the lowering is called; the drawing step draws all of
        # its writes on a copy of the layout, which its own test holds
        # (ledare/layout/stick/diagram_test.py,
        # `test_a_failed_lowering_leaves_the_layout_as_given`).
        layout, native, graph = _prepared("gf180mcuD", (0, 0))
        before = (
            list(layout.cell.shapes),
            layout.describe(),
            list(layout._stated),
            set(layout.tech.least_rows),
            layout.cell.top_to_bottom,
            layout._lowerings,
        )
        with self.assertRaises(ConstraintError) as raised:
            apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertIs(layout.native_rows, native)
        self.assertEqual(
            (
                list(layout.cell.shapes),
                layout.describe(),
                list(layout._stated),
                set(layout.tech.least_rows),
                layout.cell.top_to_bottom,
                layout._lowerings,
            ),
            before,
        )
        self.assertIsNotNone(raised.exception.crossings)

    def test_a_failed_lowering_on_pinned_rows_keeps_what_its_room_reads(
        self,
    ) -> None:
        # On rows that the layout pins, the lowering raises an error of its
        # own, with the room; it keeps what the room's request reads of the
        # lowering that failed (passes.rs's `room_of`), the orders that it
        # stated and the crossings that its discovery found, as the errors
        # made from it do.
        layout, native, graph = _prepared("gf180mcuD", (0, 0))
        with self.assertRaises(ConstraintError) as raised:
            lower(layout.snapshot(), graph, native.pins, objects_of(native))
        error = raised.exception
        self.assertIsNotNone(error.crossings)
        for copied in (error.located(str.upper), error.noted("a note")):
            self.assertIs(copied.orders, error.orders)
            self.assertIs(copied.crossings, error.crossings)

    def test_a_failed_lowering_leaves_the_rows_as_given(self) -> None:
        # The track case on rows at their least, auto: the lowering needs
        # them further apart, and its solve places them again, wider, on its
        # snapshot; a failure there, of the drawing request on the rows
        # placed again, leaves them where they were given, by the lowering
        # and by the drawing step, so that the caller's rows are the
        # layout's again.
        for how in ("lower", "draw"):
            with self.subTest(how=how):
                layout, native, expanded, draw = _staged("gf180mcuD", (None, None))
                shapes, described = list(layout.cell.shapes), layout.describe()
                fault = LayoutError("a fault on the rows placed again")
                with (
                    mock.patch.object(lowered, "drawing", side_effect=fault) as asked,
                    self.assertRaisesRegex(LayoutError, "a fault on the rows"),
                ):
                    if how == "lower":
                        _, _, graph = _prepared("gf180mcuD", (None, None))
                        apply_lowering(layout, graph, native.pins, objects_of(native))
                    else:
                        draw()
                (request,) = [call.args[0] for call in asked.call_args_list]
                self.assertNotEqual(
                    request.native_rows, request.first.placed.native_rows
                )
                self.assertIs(layout.native_rows, native)
                self.assertEqual(layout.cell.shapes, shapes)
                if how == "lower":
                    self.assertEqual(layout.describe(), described)

    def test_a_grid_step_less_needs_that_step(self) -> None:
        # Each gap a grid step narrower than the least: the error asks for
        # the step back, between those two rows alone.
        for pdk, least in _LEAST.items():
            grid = pdks.load(pdk).descriptor.grid_nm
            for i, pair in enumerate((("upper", "tail"), ("tail", "taps"))):
                with self.subTest(pdk=pdk, between=pair):
                    gaps = list(least)
                    gaps[i] -= grid
                    error = _refused(self, pdk, gaps)
                    assert error.room is not None and error.room.gaps is not None
                    wider = [
                        (g.upper, g.lower, g.least - g.placed)
                        for g in error.room.gaps
                        if g.least > g.placed
                    ]
                    self.assertEqual(wider, [(*pair, grid)])

    def test_the_room_is_found_once_it_is_asked_for(self) -> None:
        # Finding the room is a solve of its own, which a caller that
        # recovers from the error doesn't pay for: the lowering finds it
        # when the error's room or its message is asked for.
        layout, native, graph = _prepared("gf180mcuD", (0, 0))
        with self.assertRaises(ConstraintError) as caught:
            apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertIn("More room between the rows", str(caught.exception))
        self.assertIsNotNone(caught.exception.room)

    def test_a_work_limit_met_finding_the_room_is_said_in_the_conflicts_place(
        self,
    ) -> None:
        # Finding the room is a lowering of its own, which may meet a work
        # limit. Where the room is found at once, on gaps that may widen,
        # the limit is raised in the conflict's place and `draw` locates it
        # (`diagram.located`); on pinned gaps the room is found when the
        # error's message asks for it, and the message gives the same
        # limit's words, located alike, where it raised the limit before:
        # a traceback's text has them, as the sweep's report of a variant's
        # failure (`traceback.format_exc`), where it read "<exception str()
        # failed>". The banner that the drawing step prints before them,
        # which stick_layout's `main` printed here until step 8c-2 of
        # proposals/layout_in_rust.md, draw/'s draw_test holds alike of the
        # program and the Python's step, of a limit met finding the room
        # that names its pairs (`test_a_conflicts_room_is_said_alike_of_every_result`),
        # as stick/cases may not depend on draw/. The limit's open choices name a thing
        # of the diagram's, so that its words are located. The drawing
        # reads the diagram's source from a copy, removed once it has
        # unwound, as `DiagramLayout.drawn` removes a sweep's derived source
        # before the sweep says the error: the words are located all the
        # same, and the room, asked for, raises the limit as it did.
        pdk = "gf180mcuD"
        fixture = case("landings", "track")
        given = fixture.stick()
        copied = Path(tempfile.mkdtemp()) / given.path.name
        shutil.copyfile(given.path, copied)
        stick = dataclasses.replace(given, path=copied)
        _, _, expanded, draw = _staged(pdk, (0, 0), stick=stick)
        labelled = {o.name for o in expanded.graph.orders if o.label}
        placed = sorted(set(diagram.places(expanded)) - labelled)[0]
        limit = _limit(placed)
        expected = str(diagram.located(limit, stick, expanded))
        self.assertIn(f"{placed} (", expected)
        with mock.patch.object(lowered, "room_of", side_effect=limit) as asked:
            with self.assertRaises(ConstraintError) as caught:
                draw()
            # Nothing finds the room until its message asks for it.
            asked.assert_not_called()
            shutil.rmtree(copied.parent)
            error = caught.exception
            # Said, however often, as the limit's words, of one room's
            # request; a traceback of all its chain says the error that it
            # was located of too, which asks for its room once of its own.
            for _ in range(3):
                self.assertEqual(str(error), expected)
            self.assertEqual(asked.call_count, 1)
            reported = "".join(traceback.format_exception(error))
            self.assertTrue(reported.endswith(f"ConstraintError: {expected}\n"))
            self.assertNotIn("<exception str() failed>", reported)
            self.assertEqual(asked.call_count, 1)
            for _ in range(2):
                "".join(traceback.TracebackException.from_exception(error).format())
                self.assertEqual(asked.call_count, 2)
            # The room, asked for, raises the limit, located, each time.
            with self.assertRaises(WorkLimit) as raised:
                error.room
            self.assertEqual(str(raised.exception), expected)
            self.assertEqual(asked.call_count, 3)

    def test_a_work_limit_is_located_where_the_conflict_names_nothing_placed(
        self,
    ) -> None:
        # The conflict of the pinned case, its names' places gone from the
        # expansion, so that it names nothing placed and is given as it is;
        # the limit met finding its room names a thing that is placed, and
        # its words locate it all the same, as where the room is found at
        # once.
        pdk = "gf180mcuD"
        stick = case("landings", "track").stick()
        _, _, expanded, draw = _staged(pdk, (0, 0))
        with mock.patch.object(lowered, "room_of", side_effect=_limit("")) as asked:
            with self.assertRaises(ConstraintError) as caught:
                draw()
            plain = caught.exception.__context__
            assert isinstance(plain, ConstraintError) and plain.conflict is not None
            names = {n for row in plain.conflict.rows for n in (*row.names, row.source)}
            bare = expansion_pb2.Expanded()
            bare.CopyFrom(expanded)
            kept = [o for o in bare.provenance if o.name not in names]
            del bare.provenance[:]
            bare.provenance.extend(kept)
            for o in bare.provenance:
                if f"$row.{o.row}" in names:
                    o.row = ""
            labelled = {o.name for o in bare.graph.orders if o.label}
            placed = sorted(set(diagram.places(bare)) - labelled - names)[0]
            limit = _limit(placed)
            asked.side_effect = limit
            said = diagram.located(plain, stick, bare)
            # Given as it is: nothing of the conflict's is placed.
            self.assertEqual(said.args, plain.args)
            expected = str(diagram.located(limit, stick, bare))
            self.assertIn(f"{placed} (", expected)
            self.assertEqual(str(said), expected)

    def test_a_room_that_fails_otherwise_is_said_after_the_conflict(self) -> None:
        # A room's request that fails otherwise than at a work limit, here a
        # RuntimeError, is said after the conflict as a room unfound, the
        # error's class and its words, as before: not as a limit's words.
        _, _, _, draw = _staged("gf180mcuD", (0, 0))
        fault = RuntimeError("the room's own fault")
        with mock.patch.object(lowered, "room_of", side_effect=fault):
            with self.assertRaises(ConstraintError) as caught:
                draw()
            said = str(caught.exception)
        self.assertIn(
            "\nThe room between the rows that they need couldn't be found: "
            "RuntimeError: the room's own fault",
            said,
        )
        self.assertIsNone(caught.exception.room)

    def test_a_conflict_across_x_says_nothing_of_the_rows(self) -> None:
        # Two vias at the tail's outer drains, the right one ordered left
        # of the left one: no gap between the rows moves either, so the
        # error lists the conflict alone.
        layout, native, _ = _prepared("gf180mcuD", (0, 0))
        tail = native.rows[1]
        left, right = (tail.sources("tail", kind="sd")[i] for i in (0, -1))
        graph = core.Graph(
            nodes=(
                core.Pin("left_pin", left),
                core.Via("left_via", "m1", "m2", at="left_pin"),
                core.Pin("right_pin", right),
                core.Via("right_via", "m1", "m2", at="right_pin"),
            ),
            segments=(core.Segment("link", "m2", "left_via", "right_via", "right"),),
            orders=(
                SpatialOrder("left_to_right", ("right_via", "left_via"), "crossed"),
            ),
        )
        with self.assertRaises(ConstraintError) as caught:
            apply_lowering(layout, graph, native.pins, _layerless(native))
        self.assertIsNone(caught.exception.room)
        self.assertNotIn("room", str(caught.exception))

    def _within(self, native: NativeRows) -> core.Graph:
        """A via on the tail's drain ordered above the tail's own bound."""
        tail = native.rows[1]
        (source, *_) = tail.sources("tail", kind="sd")
        return core.Graph(
            nodes=(
                core.Pin("pin", source),
                core.Via("via", "m1", "m2", at="pin"),
                core.Junction("end", "m2"),
            ),
            segments=(core.Segment("stub", "m2", "via", "end", "right"),),
            orders=(SpatialOrder("bottom_to_top", (tail.obstacle, "via"), "above"),),
        )

    def test_where_no_gaps_would_do_the_error_says_so(self) -> None:
        # A via on the tail's drain ordered above the tail's own bound:
        # moving rows apart moves the via with its row. The error says what
        # can't hold whatever the gaps: the via's window and the order,
        # each from the tail's offset.
        layout, native, _ = _prepared("gf180mcuD", (0, 0))
        with self.assertRaises(ConstraintError) as caught:
            apply_lowering(
                layout, self._within(native), native.pins, _layerless(native)
            )
        found = caught.exception.room
        assert found is not None and found.conflict is not None
        self.assertIsNone(found.gaps)
        message = str(caught.exception)
        lead = (
            "\nMore room between the rows wouldn't let them all hold: whatever "
            "the gaps, every row's order and x kept: these 3 can't all hold"
        )
        self.assertIn(lead, message)
        self.assertIn("order above: row.tail below via", message.split(lead)[1])
        self.assertIn("$row.tail >= pin.y", message.split(lead)[1])

    def test_on_free_gaps_the_error_leads_with_what_no_gaps_fix(self) -> None:
        # The via ordered beyond its own row's bound on rows whose gaps may
        # widen: the conflict where the rows stand, at the rules' least, is
        # moot, so the error leads with what can't hold whatever the gaps.
        # On pinned gaps, it leads with the conflict as placed.
        lead = (
            "contradictory geometry constraints, whatever the gaps between the "
            "rows, every row's order and x kept: these 3 can't all hold"
        )
        for gaps, leads in (((None, None), True), ((0, 0), False)):
            with self.subTest(gaps=gaps):
                layout, native, _ = _prepared("gf180mcuD", gaps)
                with self.assertRaises(ConstraintError) as caught:
                    apply_lowering(
                        layout, self._within(native), native.pins, _layerless(native)
                    )
                message = str(caught.exception)
                self.assertEqual(message.startswith(lead), leads, message)
                self.assertIn("$row.tail >= pin.y", message)

    def test_the_latch_up_distance_keeps_the_rows_within_reach_of_their_tap(
        self,
    ) -> None:
        # With a latch-up distance just short of what the rows allow the
        # upper row at the least gaps, those gaps would put the row out of
        # reach, and no others fit; with that distance, they do. The rows
        # hold it by its furthest point from vss's contacts as placed, as
        # the sign-off check measures it, and by how much further apart the
        # gaps move the two rows, which a point's distance grows by no more
        # than, less the measure's tolerance.
        pdk = pdks.load("gf180mcuD")
        _, near, _ = _prepared(pdk.name, (0, 0))
        _, least, _ = _prepared(pdk.name, _LEAST[pdk.name])
        upper, _, taps = near.rows
        drawing = tap_distance.Drawing.of(near.shapes)
        far = tap_distance.Distances(drawing).furthest(upper.active)
        wider = least.rows[0].offset - least.rows[2].offset - upper.offset + taps.offset
        fit = math.ceil(far.distance + far.tolerance) + wider
        for limit, fits in ((fit - pdk.descriptor.grid_nm, False), (fit, True)):
            with self.subTest(limit=limit):
                error = _refused(self, pdk.name, (0, 0), _limited(pdk, limit))
                assert error.room is not None
                if fits:
                    assert error.room.gaps is not None
                    self.assertEqual(
                        tuple(g.least for g in error.room.gaps), _LEAST[pdk.name]
                    )
                else:
                    self.assertIsNone(error.room.gaps)


@generator(parameters=CaseParameters, ports=[inout("x"), inout("ibias"), ground("vss")])
def tall_between_taps(p: CaseParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The track case's block (landings.py's `landing_track`) with the
    upper row's transistor's four fingers 4 um wide rather than 1."""
    core_devices = pdk.device_class("core")
    for name, device, d, g, s in (
        (
            "M0",
            core_devices.nmos(w=units.um(24), l=units.um(1), fingers=12),
            "tail",
            "ibias",
            "vss",
        ),
        (
            "M5",
            core_devices.nmos(w=units.um(4), l=units.um(1), fingers=2),
            "ibias",
            "ibias",
            "vss",
        ),
        (
            "M1",
            core_devices.nmos(w=units.um(16), l=core_devices.min_length_nm, fingers=4),
            "x",
            "x",
            "tail",
        ),
    ):
        netlist.add(name, device, d=d, g=g, s=s, b="vss")


# The track case between two tap rows of vss, `top` above the upper row,
# and columns beyond the rows that join the two rails; of `tall_between_taps`'s block,
# whose upper row's fingers are 4 um wide, so that with every gap at its
# least neither tap row holds all of it within the distance that the two
# together hold it at.
_BETWEEN = variant("landings", "track", "landings_track_between_taps.stk")
_TALL = dataclasses.replace(_BETWEEN, schematic=tall_between_taps)


def _between_taps(
    pdk: str,
    gaps: Sequence[int | None] = (None, None, None),
    fixture: fixture_goldens.Fixture = _TALL,
    on: pdks.Pdk | None = None,
    orders: Sequence[Ordered] = (),
) -> Drawing:
    """`_BETWEEN` drawn of ``fixture``'s block at ``gaps``, the tail kept at
    single cuts, with ``orders`` stated, on ``on`` where given. tail keeps
    single cuts, as the subject is the reach of two tap rows, not the cuts:
    on sky130A, the room that tail's second cuts need around the tail would
    move the tap rows further apart than they can hold the upper row
    together, and where that distance refuses the room, the lowering keeps
    them at one cut rather than refuse it."""
    single = single_cuts("tail", why="the test's subject is the reach, not the cuts")
    return drawn(
        "landings",
        "track",
        pdk,
        change=_stating(single, *orders),
        placing=_at(*gaps),
        on=on,
        fixture=fixture,
    )


def _drawn_between_taps(
    pdk: str,
    gaps: Sequence[int | None],
    fixture: fixture_goldens.Fixture,
) -> diagram.DrawnLayout:
    """`_BETWEEN` drawn of ``fixture``'s block at ``gaps`` by the drawing
    program, the tail kept at single cuts, as `_between_taps` draws it."""
    single = single_cuts("tail", why="the test's subject is the reach, not the cuts")
    return _program(
        "landings",
        "track",
        pdk,
        change=_stating(single),
        placing=_at(*gaps),
        fixture=fixture,
    )


def _placed_between(
    pdk: str,
    gaps: Sequence[int | None],
    fixture: fixture_goldens.Fixture = _TALL,
) -> NativeRows:
    """`_BETWEEN`'s rows of ``fixture``'s block placed at ``gaps``."""
    _, native, _ = prepared(
        "landings", "track", pdk, placing=_at(*gaps), fixture=fixture
    )
    return native


class TwoTapRowsTest(unittest.TestCase):
    def test_two_tap_rows_hold_a_row_together_by_what_is_left_of_twice_it(
        self,
    ) -> None:
        # The upper row between two tap rows, neither of which holds it
        # alone at a latch-up distance L with every gap at its least: the
        # routing's room moves them `spread` further apart than there, more
        # than L - t - F (t the measure's tolerance, F the furthest point's
        # distance from both together, at the rows' least), so that a reach
        # by that alone would refuse it, and no more than 2(L - t) - S (S
        # the greatest sum of a point's distances to each), as each point is
        # then no further than half the sum from the nearer: each keeps the
        # row's distance, measured again, within L - t. The rows move apart
        # and the finished cell passes the sign-off check. A nanometre less,
        # or a grid step, and the reach refuses the room, named with how far
        # it lets the two move. There the orders that the solve took are
        # stated, as the subject is the reach, not the orders.
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                grid = pdk.descriptor.grid_nm
                placed = _placed_between(name, (0, 0, 0))
                top, upper, _, taps = placed.rows
                shapes = tap_distance.Drawing.of(placed.shapes)

                def of(tap_row: NativeRow) -> tap_distance.Distances:
                    contacts = tuple(
                        c for c in shapes.contacts if c.overlaps(tap_row.active)
                    )
                    return tap_distance.Distances(
                        dataclasses.replace(shapes, contacts=contacts)
                    )

                alone = min(of(r).furthest(upper.active).distance for r in (taps, top))
                far = tap_distance.Distances(shapes).furthest(upper.active)
                summed = tap_distance.widest_sum(of(taps), of(top), upper.active)
                wide_drawing = _between_taps(name)
                wide = wide_drawing.rows
                spread = (wide.rows[0].offset - wide.rows[3].offset) - (
                    top.offset - taps.offset
                )
                t = far.tolerance
                limit = math.ceil((summed.distance + spread) / 2 + t)
                self.assertGreater(spread, limit - t - far.distance)
                self.assertGreaterEqual(2 * (limit - 1) - t - summed.distance, spread)
                self.assertLess(limit, alone)
                varied = _limited(pdk, limit)
                layout = _between_taps(name, on=varied).layout
                assert layout.native_rows is not None
                self.assertEqual(_gaps(layout.native_rows), _gaps(wide))
                # The tap distance's findings as the sign-off program
                # reports them on the varied rules.
                report = measuring.measure(
                    layout.cell.library(varied.name), layout.schematic.package, varied
                )
                self.assertNotIn("tap_distance", [e.hazard for e in report.errors])
                found = [f for f in report.findings if f.hazard == "tap_distance"]
                self.assertLessEqual(max(f.ratio for f in found), 1)
                for less in (1, grid):
                    with self.subTest(less=less):
                        lower_limit = limit - less
                        with (
                            mock.patch.object(
                                lowered, "drawing", wraps=lowered.drawing
                            ) as asked,
                            self.assertRaises(ConstraintError) as caught,
                        ):
                            _between_taps(
                                name,
                                on=_limited(pdk, lower_limit),
                                orders=tuple(
                                    o.order
                                    for c in wide_drawing.layout.lowered_choices
                                    for o in c.orders
                                ),
                            )
                        # The first request fails, and no drawing is asked
                        # for. No gaps would do.
                        asked.assert_not_called()
                        self.assertIsNone(caught.exception.room)
                        slack = max(
                            math.floor(lower_limit - t - far.distance),
                            math.floor(2 * (lower_limit - t) - summed.distance),
                        )
                        self.assertIn(
                            f"row upper within {name}'s latch-up distance, "
                            f"{lower_limit / 1000:g} um, of tap rows taps and top: "
                            f"taps and top at most {slack / 1000:g} um further apart "
                            "than at their least",
                            str(caught.exception),
                        )


def _alone(native: NativeRows, name: str) -> dict[str, float]:
    """How far row ``name``'s furthest point is from each tap row's contacts
    alone, by the tap row's name, as the rows are placed."""
    shapes = tap_distance.Drawing.of(native.shapes)
    active = next(r.active for r in native.rows if r.declaration.name == name)
    found: dict[str, float] = {}
    for r in native.rows:
        if r.rail is not None and not r.contacts:
            contacts = tuple(c for c in shapes.contacts if c.overlaps(r.active))
            only = dataclasses.replace(shapes, contacts=contacts)
            found[r.declaration.name] = (
                tap_distance.Distances(only).furthest(active).distance
            )
    return found


# How far above the upper row of the track case's own block the top tap row
# stands where that centres the row between the two tap rows' contacts as
# placed: the least gap, on the grid, at which the upper row's furthest
# point is no nearer the top tap row's contacts than the bottom one's.
_CENTRED = {"gf180mcuD": 2840, "sky130A": 2535}


class PinnedTest(unittest.TestCase):
    def test_a_gap_pinned_at_its_solved_value_keeps_the_reaches(self) -> None:
        # The track case's own rows between two tap rows, the top one as far
        # above the upper row as centres it between their contacts as
        # placed (`_CENTRED`): the solve widens the gaps below the upper
        # row, which makes the top tap row the nearer, as placed with
        # either of those gaps pinned at its solved value. The reaches,
        # measured with every gap at its least, are the same, and so are
        # the discovery's orders' candidates and the arrays' selection, and
        # the cell (decisions/rows.md, "As a lowering spreads the rows,
        # ...").
        for name in _PDKS:
            given = (_CENTRED[name], None, None)
            placed = _placed_between(name, given, _BETWEEN)
            alone = _alone(placed, "upper")
            self.assertLessEqual(alone["taps"], alone["top"])
            drawing = _drawn_between_taps(name, given, _BETWEEN)
            found = derived_gaps.discovery_of([drawing.lowered])
            # What it compares is not empty, so that a discovery that lists
            # nothing fails.
            self.assertGreater(derived_gaps.candidates_found(found), 0)
            solved = _gaps(drawing.native_rows)
            for i in (1, 2):
                with self.subTest(pdk=name, gap=i):
                    pinned = [*given[:i], solved[i], *given[i + 1 :]]
                    again = _placed_between(name, pinned, _BETWEEN)
                    alone = _alone(again, "upper")
                    self.assertLess(alone["top"], alone["taps"])
                    self.assertEqual(
                        (again.reaches, again.stepped),
                        (placed.reaches, placed.stepped),
                    )
                    again_drawn = _drawn_between_taps(name, pinned, _BETWEEN)
                    self.assertEqual(
                        derived_gaps.discovery_of([again_drawn.lowered]), found
                    )
                    self.assertTrue(
                        derived_gaps.compared(
                            derived_gaps.Drawing.of_program(drawing),
                            derived_gaps.Drawing.of_program(again_drawn),
                            name,
                        ).same_cells
                    )


class StepTest(unittest.TestCase):
    """A row's latch-up distance that steps as the rows move apart, a
    choice of the solve's, on the crossings' quad on gf180mcuD, every gap
    free, as varied to allow 7 um and 12 um where n-diffusion stands far
    enough from an n-well: the routing needs quad1 further above the
    ground's tap than 7 um holds it, and no further than 12 um does."""

    def drawn(self, pdk: pdks.Pdk, gaps: Placing = _free(5)) -> NativeRows:
        """The quad's rows drawn on ``pdk`` at ``gaps``."""
        # The rooms of the end pads move what the test measures, which is
        # not their subject (decisions/routing.md, "The lowering keeps the
        # room of the end pad ...").
        quiet = no_end_pads(why="the test's subject isn't the rooms")
        return _program(
            "crossings",
            "quad",
            pdk.name,
            change=_stating(quiet),
            placing=gaps,
            on=pdk,
        ).native_rows

    def space(self, native: NativeRows) -> float:
        """How far quad1's n-diffusion stands from an n-well."""
        quad1 = next(r for r in native.rows if r.declaration.name == "quad1")
        spaces = tap_distance.Distances(tap_distance.Drawing.of(native.shapes))
        return spaces.well_space(quad1.active, 50_000)

    def test_the_solve_takes_the_step_that_holds_a_row(self) -> None:
        # Where 7 um holds quad1 nearer the ground's tap than the routing
        # needs it, the solve takes 12 um, at which the loads' n-well
        # stands far enough: the drawn rows stand quad1 beyond the first
        # step's reach and within the second's, and its n-diffusion at
        # least the step's 1 um from the well.
        native = self.drawn(_stepped(pdks.load("gf180mcuD"), 7000, 12_000, 1000))
        (stepped,) = [s for s in native.stepped if s.row == "quad1"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit), (7000, 12_000))
        at = {r.declaration.name: r.offset for r in native.rows}
        apart = at["quad1"] - at["vss"]
        self.assertGreater(apart, low.reach.most)
        self.assertLessEqual(apart, high.reach.most)
        self.assertGreaterEqual(self.space(native), 1000)

    def test_the_solve_widens_the_space_that_a_step_needs(self) -> None:
        # 12 um from 4 um: the solve stands the loads further above quad1
        # than the routing needs, so that quad1's n-diffusion stands 4 um
        # from their n-well.
        base = pdks.load("gf180mcuD")
        near = _gaps(self.drawn(_stepped(base, 7000, 12_000, 1000)))
        native = self.drawn(_stepped(base, 7000, 12_000, 4000))
        self.assertGreaterEqual(self.space(native), 4000)
        self.assertGreater(_gaps(native)[1], near[1])

    def test_a_step_left_alone_keeps_its_space(self) -> None:
        # 12 um from 4 um, and below that 5 um, which doesn't hold quad1
        # even at the rows' least; the loads at least 5 um above quad1 as
        # placed, where its n-diffusion stands 4 um and more from their
        # n-well: the one step left is an option of its own, which needs
        # its space, as a choice's does.
        pdk = _stepped(pdks.load("gf180mcuD"), 5000, 12_000, 4000)
        native = self.drawn(pdk, _free(5, {1: 5000}))
        (stepped,) = [s for s in native.stepped if s.row == "quad1"]
        (step,) = stepped.steps
        self.assertEqual(step.limit, 12_000)
        # quad1's n-diffusion, and quad2's, within 4 um of the loads' well at
        # the rows' least.
        self.assertEqual(
            [(a.lower, a.upper) for a in step.apart],
            [("quad2", "load"), ("quad1", "load")],
        )
        self.assertGreaterEqual(self.space(native), 4000)

    def test_a_step_whose_space_a_pinned_gap_keeps_short_is_refused(self) -> None:
        # The loads' gap above quad1 pinned at what the routing draws them
        # at where 12 um holds from 1 um, which keeps quad1's n-diffusion
        # under 4 um from their n-well: at 7 um alone, or with 12 um only
        # from 4 um, nothing holds quad1 where the routing needs it, and the
        # reach refuses it, or the choice of its step.
        base = pdks.load("gf180mcuD")
        drawn_at = _gaps(self.drawn(_stepped(base, 7000, 12_000, 1000)))[1]

        def pinned(declared: Declarations) -> None:
            _free(5)(declared)
            gap = declared.frames[0].gaps[1]
            gap.Clear()
            gap.nm = drawn_at

        self.assertLess(
            self.space(self.drawn(_stepped(base, 7000, 12_000, 1000), pinned)), 4000
        )
        for pdk, why in (
            (
                _limited(base, 7000),
                "row quad1 within gf180mcuD's latch-up distance, 7 um",
            ),
            (
                _stepped(base, 7000, 12_000, 4000),
                "at a step of their latch-up distance",
            ),
        ):
            with (
                self.subTest(why=why),
                self.assertRaisesRegex(diagram.DrawingRefused, why) as caught,
            ):
                self.drawn(pdk, pinned)
            self.assertIsInstance(caught.exception.lowering, ConstraintError)


class WidenedTest(unittest.TestCase):
    def test_auto_gaps_draw_what_the_least_draw_stated(self) -> None:
        # Placed as near as the rules let them, the rows are placed again
        # at the least gaps that the case needs with every via's second
        # cut, and the layout is the one that those gaps, stated, draw.
        for pdk, least in _AUTO.items():
            with self.subTest(pdk=pdk):
                layout = _track(pdk, (None, None))
                native = layout.native_rows
                self.assertEqual(_gaps(native), least)
                self.assertEqual(layout.lowered.cuts_kept, ())
                self.assertEqual(native.stated, (auto, auto))
                self.assertIn(
                    f"gaps (nm): {least}, stated as (auto, auto)", layout.describe()
                )
                stated = _track(pdk, least)
                self.assertEqual(layout.cell.fingerprint(), stated.cell.fingerprint())

    def test_gaps_that_fit_stay_as_stated(self) -> None:
        # At least 800 nm, which the case fits in with every via's second
        # cut: what 800 draws.
        def at_least(declared: Declarations) -> None:
            (frame,) = declared.frames
            del frame.gaps[:]
            frame.gaps.add(at_least=800)
            frame.gaps.add(at_least=800)

        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                wide = _program(
                    "landings", "track", pdk, change=_stating(_QUIET), placing=at_least
                )
                self.assertEqual(
                    wide.cell.fingerprint(), _track(pdk, (800, 800)).cell.fingerprint()
                )

    def test_a_pinned_gap_stays_and_the_error_says_so(self) -> None:
        # The tail as near its tap as the rules let it, pinned: the room
        # that the routing needs there isn't the lowering's to give, so it
        # fails, and the error names the gap that the layout pins.
        error = _refused(self, "gf180mcuD", (None, 0))
        self.assertIn("tail to taps 425 nm (placed 160, pinned)", str(error))
        assert error.room is not None
        self.assertFalse(error.room.widens)

    def test_lower_places_the_rows_again_for_authored_routing(self) -> None:
        # The case's expansion, lowered as a script's graph is: the lowering
        # places the rows again itself, where its solve put them, and its
        # pins and objects of the rows with them, whether or not it widens
        # frames, and says on which rows it drew; the rows as they stood
        # before are refused, by the lowering and by the drawing step.
        layout, native, graph = _prepared("gf180mcuD", (None, None))
        args = (graph, native.pins, objects_of(native))
        lowering = apply_lowering(layout, *args, widen=False)
        moved = layout.native_rows
        assert moved is not None
        self.assertIs(lowering.native, moved)
        self.assertEqual(_gaps(moved), _AUTO["gf180mcuD"])
        with self.assertRaisesRegex(LayoutError, "before a lowering placed the rows"):
            apply_lowering(layout, *args)
        layout.finish()

    def test_nothing_drawn_after_the_rows_is_left_behind(self) -> None:
        # A shape drawn between placing the rows and the routing would no
        # longer stand where the rows are, so the rows aren't placed again.
        layout, _, _, draw = _staged("gf180mcuD", (None, None))
        layout.cell.add("m4", Rect(30000, 0, 30500, 500), "x", cell_pb2.Shape.BLOCK)
        with self.assertRaisesRegex(LayoutError, "drawn before the routing"):
            draw()

    def test_nothing_drawn_before_the_rows_is_left_behind(self) -> None:
        # Nor a shape drawn before the rows are placed, which stays where it
        # is.
        def shape(layout: Layout) -> None:
            layout.cell.add("m4", Rect(30000, 0, 30500, 500), "x", cell_pb2.Shape.BLOCK)

        _, native, _, draw = _staged("gf180mcuD", (None, None), before=shape)
        self.assertEqual(native.stated, (auto, auto))
        with self.assertRaisesRegex(LayoutError, "drawn before the routing"):
            draw()


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
