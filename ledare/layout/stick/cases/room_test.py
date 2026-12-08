# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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

Every case draws through the drawing program, the case's rows' declarations
and its `Expanded` edited between the steps (`Fixture.edited`, `TestEdits`),
reading initial placements from the build's rows step (`Fixture.placed`) and
intercepting `lower` via `lower_stand_in` where request counts or synthetic
room limits are checked.

Usage: room_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import copy
import dataclasses
import math
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.drawers import diagram_drawer
from ledare.layout.drawers.diagram_edits import TestEdits, drawn_with_test_edits
from ledare.layout.geometry import Rect
from ledare.layout.routing import derived_gaps
from ledare.layout.routing.lowering import (
    lower_stand_in,
    lowering_pb2,
    messages,
    rows_messages,
)
from ledare.layout.routing.lowering.failures import Limit, OpenChoices, Spent
from ledare.layout.routing.lowering.metric import ConstraintError, RowGap, WorkLimit
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.lowering.rows import Rows as LoweredRows
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed import auto
from ledare.layout.rows.taps import taps as tap_distance
from ledare.layout.statements import NoEndPads, Ordered, Stated, single_cuts
from ledare.layout.statements_messages import message_of
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.toolbox.signoff.program import measuring
from third_party.python import sharded_unittest

Change = Callable[[expansion_pb2.Expanded], None]
Placing = Callable[[Declarations], None]

_PDKS = ("gf180mcuD", "sky130A")

# The least gaps that the track case draws in, between the upper row and
# the tail and between the tail and vss's tap, in nm, as the room of its
# rows placed as near as the rules let them reports them.
_LEAST = {"gf180mcuD": (320, 370), "sky130A": (240, 245)}
# The gaps that the lowering places the rows at where they are free, as
# the solve decides the cuts and the gaps together.
_AUTO = {"gf180mcuD": (580, 630), "sky130A": (400, 245)}

# Stand-in script for `lower` that forwards call 0 to the real `lower` binary
# and returns a pre-serialised `Result` on call 1 (the room request), while
# recording every `LoweringRequest` into `<record_dir>/<n>.request.binpb`.
_ROOM_OVERRIDE_SCRIPT = """import pathlib, subprocess, sys
real_lower = sys.argv[1]
record_dir = pathlib.Path(sys.argv[2])
room_result = pathlib.Path(sys.argv[3])
args = sys.argv[4:]
record_dir.mkdir(parents=True, exist_ok=True)
n = len(list(record_dir.glob("*.request.binpb")))
payload = sys.stdin.buffer.read()
(record_dir / f"{n}.request.binpb").write_bytes(payload)
if n == 0:
    ran = subprocess.run([real_lower, *args], input=payload, capture_output=True)
    sys.stdout.buffer.write(ran.stdout)
    sys.stderr.buffer.write(ran.stderr)
    sys.exit(ran.returncode)
sys.stdout.buffer.write(room_result.read_bytes())
"""


def _rect(message: cell_pb2.Rect) -> Rect:
    return Rect(message.x0, message.y0, message.x1, message.y1)


def _real_lower() -> Path:
    files = runfiles.Create()
    located = files.Rlocation(lower_stand_in.LOWER_RLOCATION) if files else None
    assert located is not None and Path(located).exists()
    return Path(located)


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
_QUIET = NoEndPads((), (), "the test's subject isn't the rooms", ())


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
) -> diagram_drawer.DrawnLayout:
    """The case ``name`` of ``family``, or ``fixture``, drawn on ``pdk`` by
    the drawing program, with what ``change`` changes of its expansion and
    ``placing`` of its rows' declarations (`_edits`), on ``on`` where given,
    its lowering at ``limits`` where given: a DrawingRefused where it is
    refused."""
    found = fixture or fixture_goldens.case(family, name)
    return found.edited(pdk, _edits(change, placing), on=on, limits=limits)


def _drawer_with_stand_in(
    fixture: fixture_goldens.Fixture, files: Path, wrapper: Path
) -> diagram_drawer.DiagramLayout:
    """`fixture`'s drawer with its drawing program wrapped to resolve `lower`
    from the stand-in runfiles directory `files`."""
    programs = fixture_goldens.programs()
    assert programs.draw is not None
    wrapped = lower_stand_in.wrap_draw(wrapper, draw_bin=programs.draw, files=files)
    return dataclasses.replace(
        fixture.layout(), programs=dataclasses.replace(programs, draw=wrapped)
    )


def _track(
    pdk: str,
    gaps: Sequence[int | None],
    on: pdks.Pdk | None = None,
    limits: Limits | None = None,
) -> diagram_drawer.DrawnLayout:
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


def _refused(
    test: unittest.TestCase,
    pdk: str,
    gaps: Sequence[int | None],
    on: pdks.Pdk | None = None,
) -> diagram_drawer.DrawingRefused:
    """The drawing program's refusal of the track case at ``gaps``, a
    conflict of the lowering's, whose record holds it (`_track`)."""
    with test.assertRaises(diagram_drawer.DrawingRefused) as caught:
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


def _gaps(native: LoweredRows) -> tuple[int, ...]:
    """The gaps between the rows' envelopes, top to bottom, as placed."""
    return tuple(
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:], strict=False)
    )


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


# Exact unlocated refusal raised when the pinned track case's conflict names
# nothing placed in the diagram (gf180mcuD, gaps (0, 0), end pads released).
_BARE_CONFLICT_REFUSAL = (
    "contradictory geometry constraints: these 4 can't all hold, as they add "
    "up to 0 >= 0.21 um:\n"
    "  order completed: native.taps.rail below t_tail.tail/tail.tail.sd.3.via: "
    "native.taps.rail below t_tail.tail/tail.tail.sd.3.via on m1, 0.255 um "
    "apart on m1 by Ledare's relaxed space, which least_spaces(...) would let "
    "stand at the least: "
    "$pad.t_tail.tail/tail.tail.sd.3.via.m1.y0 >= 0.625 um\n"
    "  t_tail.tail/tail.tail.sd.3.via: its m1 by its cuts: "
    "t_tail.tail/tail.tail.sd.3.via.y >= "
    "$pad.t_tail.tail/tail.tail.sd.3.via.m1.y0 + 0.19 um\n"
    "  above(tail, t_tail): row.tail above "
    "t_tail.tail/tail.tail.sd.3-tail.tail.sd.4: $row.tail >= "
    "t_tail.tail/tail.tail.sd.3.via.y + 2.145 um\n"
    "  tail above taps as placed, pinned: $row.tail <= 2.75 um\n"
    "More room between the rows would let them all hold, at the least upper to "
    "tail 320 nm (placed 240) and tail to taps 370 nm (placed 160): "
    "rows' gaps=[320, 370] nm, top to bottom."
)

# Exact located work-limit refusal raised when finding the room of the same
# conflict meets a budget naming `l_col/t_tail-t_upper` (still placed in
# `landings_track.stk`).
_ROOM_LIMIT_REFUSAL = (
    "the room's metric solve exhausted its total budget of 2 of CP-SAT's "
    "deterministic units: its 1 solve spent 2 of them; to shrink the solve, state each via's "
    'cuts as a drawing that finished chose them, use `cut_choices("heuristic")` '
    "or draw a large layout as subcells; the pass left open 1 choice of a via's "
    "cuts\n"
    "What a version of the diagram that drew chose is in `bazel build "
    ":<block>_<pdk>_choices`, with the statement that states each as chosen "
    'where it has one: a via\'s cuts as `cuts = "two_y"` on its join. '
    "`bazel run :<block>_stick_pin -- --pdk=<pdk>` draws the diagram at raised "
    "limits and writes those statements into it, under a switch, where they draw "
    "the same cell.\n"
    "The choices of vias' cuts that it left open, each named by the first via "
    "of its group, which stands for the vias that choose their cuts with it: "
    "l_col/t_tail-t_upper (landings_track.stk:9:17).\n"
    "Where the diagram writes them:\n"
    "landings_track.stk:9:17: l_col/t_tail-t_upper: a piece of `l_col`\n"
    '                l_col := column("tail"),\n'
    "                ^^^^^^^^^^^^^^^^^^^^^^^"
)


class RoomTest(unittest.TestCase):
    def test_a_cases_failure_names_the_limits_of_its_lowering(self) -> None:
        # The rows placed as near as the rules let them, where the tracks
        # have no room: the drawing program refuses the lowering's conflict,
        # located in the diagram's places, and its record names the limits
        # that the request was solved at (draw_failure.proto): a build's, 50
        # units a level, 100,000 conflicts a search and 200 a metric, where the
        # program is given none of its flags of the lowering's limits, and
        # those that a tool gives, where given, at which the lowering's
        # program then solves. A record that dropped them would name none,
        # and a program that didn't pass them on a build's.
        error = _refused(self, "gf180mcuD", (0, 0))
        self.assertEqual(error.limits, Limits(50.0, 100_000, 200.0))
        given = Limits(20.0, 200_000, 220.0)
        with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
            _track("gf180mcuD", (0, 0), limits=given)
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertEqual(caught.exception.limits, given)

    def test_rows_too_near_report_the_least_gaps_that_fit(self) -> None:
        # Placed as near as the rules let them, the rows leave the tracks
        # no room; the error gives the least gaps that the constraints
        # need, as placed, which the case then draws in.
        fixture = fixture_goldens.case("landings", "track")
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                error = _refused(self, pdk, (0, 0))
                assert error.room is not None and error.room.gaps is not None
                first = fixture.placed(pdk, _at(0, 0))
                upper, tail, taps = first.rows.rows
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
                        f"rows' gaps=[{least[0]}, {least[1]}] nm, top "
                        "to bottom."
                    ),
                    str(error),
                )
                _track(pdk, least)

    def test_a_grid_step_less_needs_that_step(self) -> None:
        # Each gap a grid step narrower than the least: the error asks for
        # the step back, between those two rows alone.
        for pdk, least in _LEAST.items():
            grid = pdk_testing.load(pdk).descriptor.grid_nm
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

    def test_a_work_limit_is_located_where_the_conflict_names_nothing_placed(
        self,
    ) -> None:
        # The conflict of the pinned case, its names' places gone from the
        # expansion, so that the conflict itself names nothing placed; a work
        # limit met finding its room that names a thing still placed is
        # located all the same by the drawing program.
        pdk = "gf180mcuD"
        fixture = fixture_goldens.case("landings", "track")
        plain = _refused(self, pdk, (0, 0))
        assert isinstance(plain.lowering, ConstraintError)
        assert plain.lowering.conflict is not None
        names = {
            n for row in plain.lowering.conflict.rows for n in (*row.names, row.source)
        }
        chosen: list[str] = []

        def strip_conflict_places(expanded: expansion_pb2.Expanded) -> None:
            _stating(_QUIET)(expanded)
            kept = [o for o in expanded.provenance if o.name not in names]
            del expanded.provenance[:]
            expanded.provenance.extend(kept)
            for o in expanded.provenance:
                if f"$row.{o.row}" in names:
                    o.row = ""
            if not chosen:
                labelled = {o.name for o in expanded.graph.orders if o.label}
                chosen.append(
                    sorted(set(diagram.places(expanded)) - labelled - names)[0]
                )

        # Without the work limit, the conflict names nothing placed in the
        # diagram.
        with self.assertRaises(diagram_drawer.DrawingRefused) as bare_caught:
            _program(
                "landings",
                "track",
                pdk,
                change=strip_conflict_places,
                placing=_at(0, 0),
            )
        self.assertEqual(str(bare_caught.exception), _BARE_CONFLICT_REFUSAL)
        (placed,) = chosen
        limit_result = lowering_pb2.Result(
            failure=messages.failure_of(_limit(placed)),
            limits=lowering_pb2.Limits(
                work=10.0, conflicts=100_000, budget=110.0, workers=1
            ),
        )
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            record_dir = work / "recorded"
            room_path = work / "room_limit.binpb"
            room_path.write_bytes(limit_result.SerializeToString())
            script = work / "room_override.py"
            script.write_text(_ROOM_OVERRIDE_SCRIPT)
            files = work / "runfiles"
            lower_stand_in.write_launcher(
                files,
                [sys.executable, script, _real_lower(), record_dir, room_path],
            )
            drawer = _drawer_with_stand_in(fixture, files, work / "draw.sh")
            with self.assertRaises(diagram_drawer.DrawingRefused) as caught:
                drawn_with_test_edits(
                    drawer,
                    fixture.on(pdk),
                    fixture.pdk(pdk),
                    _edits(change=strip_conflict_places, placing=_at(0, 0)),
                )
            requests = lower_stand_in.recorded_requests(record_dir)
        self.assertEqual([r.WhichOneof("request") for r in requests], ["first", "room"])
        self.assertIsInstance(caught.exception.lowering, ConstraintError)
        self.assertIsInstance(caught.exception.room_limit, WorkLimit)
        assert isinstance(caught.exception.room_limit, WorkLimit)
        self.assertEqual(
            messages.failure_of(caught.exception.room_limit),
            messages.failure_of(_limit(placed)),
        )
        self.assertEqual(str(caught.exception), _ROOM_LIMIT_REFUSAL)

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
        pdk = pdk_testing.load("gf180mcuD")
        fixture = fixture_goldens.case("landings", "track")
        near = fixture.placed(pdk.name, _at(0, 0))
        least = fixture.placed(pdk.name, _at(*_LEAST[pdk.name]))
        upper, _, taps = near.rows.rows
        upper_active = _rect(near.placed_rows[0].active)
        drawing = tap_distance.Drawing.of(
            rows_messages.rows_of_message(near.rows).shapes
        )
        far = tap_distance.Distances(drawing).furthest(upper_active)
        wider = (
            least.rows.rows[0].offset
            - least.rows.rows[2].offset
            - upper.offset
            + taps.offset
        )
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


@schematic_script(parameters=CaseParameters)
def tall_between_taps(p: CaseParameters, pdk: pdks.Pdk) -> str:
    """The track case's block (landings.py's `landing_track`) with the
    upper row's transistor's four fingers 4 um wide rather than 1."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("x"), inout("ibias"), ground("vss")])
    nmos("M0", "core", d = "tail", g = "ibias", s = "vss", b = "vss", w = 24000, l = 1000, fingers = 12)
    nmos("M5", "core", d = "ibias", g = "ibias", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2)
    nmos("M1", "core", d = "x", g = "x", s = "tail", b = "vss", w = 16000, l = {least}, fingers = 4)
    """


# The track case between two tap rows of vss, `top` above the upper row,
# and columns beyond the rows that join the two rails; of `tall_between_taps`'s block,
# whose upper row's fingers are 4 um wide, so that with every gap at its
# least neither tap row holds all of it within the distance that the two
# together hold it at.
_BETWEEN = fixture_goldens.case("landings", "track").with_diagram(
    "landings_track_between_taps.stk"
)
_TALL = dataclasses.replace(_BETWEEN, schematic=tall_between_taps)


def _drawn_between_taps(
    pdk: str,
    gaps: Sequence[int | None] = (None, None, None),
    fixture: fixture_goldens.Fixture = _TALL,
    on: pdks.Pdk | None = None,
    orders: Sequence[Ordered] = (),
) -> diagram_drawer.DrawnLayout:
    """`_BETWEEN` drawn of ``fixture``'s block at ``gaps`` by the drawing
    program, the tail kept at single cuts, with ``orders`` stated, on ``on``
    where given. tail keeps single cuts, as the subject is the reach of two
    tap rows, not the cuts: on sky130A, the room that tail's second cuts need
    around the tail would move the tap rows further apart than they can hold
    the upper row together, and where that distance refuses the room, the
    lowering keeps them at one cut rather than refuse it."""
    single = single_cuts("tail", why="the test's subject is the reach, not the cuts")
    return _program(
        "landings",
        "track",
        pdk,
        change=_stating(single, *orders),
        placing=_at(*gaps),
        on=on,
        fixture=fixture,
    )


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
        single = single_cuts(
            "tail", why="the test's subject is the reach, not the cuts"
        )
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                grid = pdk.descriptor.grid_nm
                placed = _TALL.placed(name, _at(0, 0, 0))
                top, _, _, taps = placed.rows.rows
                top_active = _rect(placed.placed_rows[0].active)
                upper_active = _rect(placed.placed_rows[1].active)
                taps_active = _rect(placed.placed_rows[3].active)
                shapes = tap_distance.Drawing.of(
                    rows_messages.rows_of_message(placed.rows).shapes
                )

                def of(active: Rect) -> tap_distance.Distances:
                    contacts = tuple(c for c in shapes.contacts if c.overlaps(active))
                    return tap_distance.Distances(
                        dataclasses.replace(shapes, contacts=contacts)
                    )

                alone = min(
                    of(r).furthest(upper_active).distance
                    for r in (taps_active, top_active)
                )
                far = tap_distance.Distances(shapes).furthest(upper_active)
                summed = tap_distance.widest_sum(
                    of(taps_active), of(top_active), upper_active
                )
                wide_drawing = _drawn_between_taps(name)
                wide = _rows_of(wide_drawing)
                spread = (wide.rows[0].offset - wide.rows[3].offset) - (
                    top.offset - taps.offset
                )
                t = far.tolerance
                limit = math.ceil((summed.distance + spread) / 2 + t)
                self.assertGreater(spread, limit - t - far.distance)
                self.assertGreaterEqual(2 * (limit - 1) - t - summed.distance, spread)
                self.assertLess(limit, alone)
                varied = _limited(pdk, limit)
                drawn = _drawn_between_taps(name, on=varied)
                self.assertEqual(_gaps(_rows_of(drawn)), _gaps(wide))
                # The tap distance's findings as the sign-off program
                # reports them on the varied rules.
                report = measuring.measure(
                    drawn.library, drawn.schematic.package, varied
                )
                self.assertNotIn("tap_distance", [e.hazard for e in report.errors])
                found = [f for f in report.findings if f.hazard == "tap_distance"]
                self.assertLessEqual(max(f.ratio for f in found), 1)
                orders = tuple(o.order for o in wide_drawing.lowered.choices.orders)
                for less in (1, grid):
                    with self.subTest(less=less):
                        lower_limit = limit - less
                        with tempfile.TemporaryDirectory() as directory:
                            work = Path(directory)
                            files = work / "runfiles"
                            record_dir = work / "recorded"
                            lower_stand_in.proxy(files, record_dir)
                            drawer = _drawer_with_stand_in(
                                _TALL, files, work / "draw.sh"
                            )
                            with self.assertRaises(
                                diagram_drawer.DrawingRefused
                            ) as caught:
                                drawn_with_test_edits(
                                    drawer,
                                    _TALL.on(name),
                                    _limited(pdk, lower_limit),
                                    _edits(
                                        change=_stating(single, *orders),
                                        placing=_at(None, None, None),
                                    ),
                                )
                            requests = lower_stand_in.recorded_requests(record_dir)
                        # The first request fails, its room request finds no
                        # gaps that hold, and no drawing request is sent.
                        self.assertIsInstance(
                            caught.exception.lowering, ConstraintError
                        )
                        self.assertEqual(
                            [r.WhichOneof("request") for r in requests],
                            ["first", "room"],
                        )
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


def _rows_of(drawn: diagram_drawer.DrawnLayout) -> LoweredRows:
    """The rows that the drawing program drew `drawn` on, in the lowering's
    own types (`DrawnLayout.rows`), of a case that places rows."""
    rows = drawn.rows
    assert rows is not None, "a case that places rows"
    return rows


def _active(drawn: diagram_drawer.DrawnLayout, name: str) -> Rect:
    """Row ``name``'s active box, its transistors' diffusion, as the drawing
    program drew it: the box of the drawn cell's diffusion within the row's
    envelope, where the program drew its rows (`DrawnLayout.rows`)."""
    (row,) = [r for r in _rows_of(drawn).rows if r.name == name]
    found = [
        s.rect
        for _, s in drawn.cell.flat()
        if s.layer == "diff" and row.envelope.contains(s.rect)
    ]
    assert found, f"{name} draws no diffusion"
    return Rect.bounding(found)


def _alone(placed: placement_pb2.Placed, name: str) -> dict[str, float]:
    """How far row ``name``'s furthest point is from each tap row's contacts
    alone, by the tap row's name, as the rows are placed."""
    shapes = tap_distance.Drawing.of(rows_messages.rows_of_message(placed.rows).shapes)
    active = next(
        _rect(pr.active)
        for row, pr in zip(placed.rows.rows, placed.placed_rows, strict=True)
        if row.name == name
    )
    found: dict[str, float] = {}
    for row, pr in zip(placed.rows.rows, placed.placed_rows, strict=True):
        if row.HasField("rail") and not row.contacts:
            tap_active = _rect(pr.active)
            contacts = tuple(c for c in shapes.contacts if c.overlaps(tap_active))
            only = dataclasses.replace(shapes, contacts=contacts)
            found[row.name] = tap_distance.Distances(only).furthest(active).distance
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
            placed = _BETWEEN.placed(name, _at(*given))
            alone = _alone(placed, "upper")
            self.assertLessEqual(alone["taps"], alone["top"])
            drawing = _drawn_between_taps(name, given, _BETWEEN)
            found = derived_gaps.discovery_of([drawing.lowered])
            # What it compares is not empty, so that a discovery that lists
            # nothing fails.
            self.assertGreater(derived_gaps.candidates_found(found), 0)
            solved = _gaps(_rows_of(drawing))
            for i in (1, 2):
                with self.subTest(pdk=name, gap=i):
                    pinned = [*given[:i], solved[i], *given[i + 1 :]]
                    again = _BETWEEN.placed(name, _at(*pinned))
                    alone = _alone(again, "upper")
                    self.assertLess(alone["top"], alone["taps"])
                    self.assertEqual(
                        (again.rows.reaches, again.rows.stepped),
                        (placed.rows.reaches, placed.rows.stepped),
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


@dataclasses.dataclass(frozen=True)
class _Stood:
    """The quad's rows as the drawing program drew them, and quad1's
    n-diffusion where they stand it (`_active`)."""

    rows: LoweredRows
    quad1: Rect


class StepTest(unittest.TestCase):
    """A row's latch-up distance that steps as the rows move apart, a
    choice of the solve's, on the crossings' quad on gf180mcuD, every gap
    free, as varied to allow 7 um and 12 um where n-diffusion stands far
    enough from an n-well: the routing needs quad1 further above the
    ground's tap than 7 um holds it, and no further than 12 um does."""

    def drawn(self, pdk: pdks.Pdk, gaps: Placing = _free(5)) -> _Stood:
        """The quad's rows drawn on ``pdk`` at ``gaps``, as the drawing
        program drew them, with quad1's n-diffusion where they stand it."""
        # The rooms of the end pads move what the test measures, which is
        # not their subject (decisions/routing.md, "The lowering keeps the
        # room of the end pad ...").
        quiet = NoEndPads((), (), "the test's subject isn't the rooms", ())
        drawn = _program(
            "crossings",
            "quad",
            pdk.name,
            change=_stating(quiet),
            placing=gaps,
            on=pdk,
        )
        return _Stood(_rows_of(drawn), _active(drawn, "quad1"))

    def space(self, stood: _Stood) -> float:
        """How far quad1's n-diffusion stands from an n-well."""
        spaces = tap_distance.Distances(tap_distance.Drawing.of(stood.rows.shapes))
        return spaces.well_space(stood.quad1, 50_000)

    def test_the_solve_takes_the_step_that_holds_a_row(self) -> None:
        # Where 7 um holds quad1 nearer the ground's tap than the routing
        # needs it, the solve takes 12 um, at which the loads' n-well
        # stands far enough: the drawn rows stand quad1 beyond the first
        # step's reach and within the second's, and its n-diffusion at
        # least the step's 1 um from the well.
        native = self.drawn(_stepped(pdk_testing.load("gf180mcuD"), 7000, 12_000, 1000))
        (stepped,) = [s for s in native.rows.stepped if s.row == "quad1"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit), (7000, 12_000))
        at = {r.name: r.offset for r in native.rows.rows}
        apart = at["quad1"] - at["vss"]
        self.assertGreater(apart, low.reach.most)
        self.assertLessEqual(apart, high.reach.most)
        self.assertGreaterEqual(self.space(native), 1000)

    def test_the_solve_widens_the_space_that_a_step_needs(self) -> None:
        # 12 um from 4 um: the solve stands the loads further above quad1
        # than the routing needs, so that quad1's n-diffusion stands 4 um
        # from their n-well.
        base = pdk_testing.load("gf180mcuD")
        near = _gaps(self.drawn(_stepped(base, 7000, 12_000, 1000)).rows)
        native = self.drawn(_stepped(base, 7000, 12_000, 4000))
        self.assertGreaterEqual(self.space(native), 4000)
        self.assertGreater(_gaps(native.rows)[1], near[1])

    def test_a_step_left_alone_keeps_its_space(self) -> None:
        # 12 um from 4 um, and below that 5 um, which doesn't hold quad1
        # even at the rows' least; the loads at least 5 um above quad1 as
        # placed, where its n-diffusion stands 4 um and more from their
        # n-well: the one step left is an option of its own, which needs
        # its space, as a choice's does.
        pdk = _stepped(pdk_testing.load("gf180mcuD"), 5000, 12_000, 4000)
        native = self.drawn(pdk, _free(5, {1: 5000}))
        (stepped,) = [s for s in native.rows.stepped if s.row == "quad1"]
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
        base = pdk_testing.load("gf180mcuD")
        drawn_at = _gaps(self.drawn(_stepped(base, 7000, 12_000, 1000)).rows)[1]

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
                self.assertRaisesRegex(diagram_drawer.DrawingRefused, why) as caught,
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
                native = _rows_of(layout)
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
        self.assertIn("tail to taps 370 nm (placed 160, pinned)", str(error))
        assert error.room is not None
        self.assertFalse(error.room.widens)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest])
