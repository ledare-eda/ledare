"""What the lowering keeps off a matched group's gates, on
ledare/layout/matched_pair_case.py's pair, as the pictures' same_metal_test
and unrelated_conductors_test held their pictures (stick_blocks.md, 7e2):
the same metal over the group's gates (`SameMetal`), which with coverage
"none" keeps every shape that the lowering draws off them, choosing a place
for a column that crosses them, a track along them or a pad beside them,
and with "equal" places what crosses them so that each member's share
under it is the same, or names the conflict where none holds, the
matching test's own measure agreeing; and the keep-off of unrelated
conductors that a precise group asks for, and its waiver, which the
matching test reports.

The column cases lower the pictures' graphs kept as text
(ledare/layout/testdata/matched_free.txtpb and matched_fixed.txtpb): x rises
from the lower row's drain on the column T over the pair to the top edge,
its x the solve's or the drain's. The others lower graphs written here."""

from __future__ import annotations

import contextlib
import os
import unittest
from collections.abc import Iterator, Sequence
from dataclasses import replace
from pathlib import Path
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout import cell_pb2, matched_pair_case, statements, techniques
from ledare.layout import layout as layout_lib
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing import graph as core
from ledare.layout.routing import graph_texts, lowered
from ledare.layout.routing.lowered import Run, apply_lowering, objects_of
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.metric import ConstraintError, Room
from ledare.layout.routing.lowering.request import Request, RoomRequest
from ledare.layout.routing.lowering.results import Decision, Drawn
from ledare.layout.routing.orders import SpatialOrder, left_to_right
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import (
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.signoff.matching import matching_program

_PDKS = ("gf180mcuD", "sky130A")

KEPT = layout_lib.same_metal("M1", "M2", coverage="none")
EQUAL = layout_lib.same_metal("M1", "M2", coverage="equal")
WHY = "the column of x stands where its contact does"


def _kept(name: str) -> Path:
    """The graph kept as text ``name`` in ledare/layout/testdata."""
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"_main/ledare/layout/testdata/{name}.txtpb")
    assert found is not None and os.path.exists(found), name
    return Path(found)


def _placed(pdk_name: str, *, matched: bool = True) -> tuple[Layout, NativeRows]:
    """The pair, a group from the moderate preset up, which asks for the
    same metal (or, unmatched, the minimal preset, which doesn't), on
    `drawn_cuts_pdk`."""
    match = moderate_match if matched else minimal_match
    pdk = matched_pair_case.drawn_cuts_pdk(pdk_name)
    return matched_pair_case.placed(pdk, match, "kept" if matched else "unkept")


def _unrelated(pdk_name: str, *, precise: bool = True) -> tuple[Layout, NativeRows]:
    """The pair, a precise group, which asks for no unrelated conductors
    (or a moderate one, which doesn't), on `fixture_pdk`."""
    match = precise_match if precise else moderate_match
    name = "unrelated" if precise else "related"
    return matched_pair_case.placed(fixture_pdk(pdk_name), match, name)


def _same_metals(*stated: layout_lib.SameMetal) -> tuple[core.SameMetal, ...]:
    """``stated`` as the routing IR's same metals, as an expansion gives
    them to the lowering, named by the statement's text."""
    return tuple(core.SameMetal(str(s), s.members, s.coverage) for s in stated)


def _column(
    pdk_name: str,
    name: str,
    *stated: layout_lib.SameMetal,
    placed: tuple[Layout, NativeRows] | None = None,
) -> Layout:
    """The kept graph ``name`` lowered on the pair's rows on ``pdk_name``
    with ``stated``, stated by the layout and given to the lowering, as a
    drawing step lowers its expansion's graph with them."""
    layout, native = placed or _placed(pdk_name)
    layout.state(*stated)
    graph = replace(graph_texts.read(_kept(name)), same_metals=_same_metals(*stated))
    apply_lowering(layout, graph, native.pins, objects_of(native))
    return layout


def _gates(layout: Layout) -> dict[str, list[Rect]]:
    return techniques.gates(layout.cell.shapes, KEPT, layout._mosfets())


def _columns(layout: Layout) -> list[Rect]:
    """x's m3, T."""
    return [s.rect for s in layout.cell.shapes if s.net == "x" and s.layer == "m3"]


def _over(rects: Sequence[Rect], gates: dict[str, list[Rect]]) -> bool:
    return any(r.overlaps(g) for r in rects for c in gates.values() for g in c)


def _shares(layout: Layout, layer: str) -> dict[str, float]:
    """M1's and M2's shares of their gate area under ``layer``."""
    shapes = layout.cell.shapes
    return techniques.shares(_gates(layout), shapes, layer)


def _x_shares(layout: Layout) -> dict[str, float]:
    """Each member's share of its gate area under x's metal."""
    x = [
        s.rect
        for s in layout.cell.shapes
        if s.net == "x" and s.layer in ("m1", "m2", "m3")
    ]
    out: dict[str, float] = {}
    for member, channels in _gates(layout).items():
        area = sum(c.width * c.height for c in channels)
        under = 0
        for c in channels:
            for r in x:
                x0, y0 = max(r.x0, c.x0), max(r.y0, c.y0)
                x1, y1 = min(r.x1, c.x1), min(r.y1, c.y1)
                if x0 < x1 and y0 < y1:
                    under += (x1 - x0) * (y1 - y0)
        out[member] = under / area
    return out


class LoweringTest(unittest.TestCase):
    def test_the_lowering_keeps_a_column_off_the_gates(self) -> None:
        # Without the statement, T stands as near the access as its order
        # lets it, over a gate of the pair; with it, off them: between two
        # gates on gf180mcuD, where a column fits over a contact, and beyond
        # the pair's last gate on sky130A, where none fits between two.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                plain = _column(pdk_name, "matched_free")
                self.assertTrue(_over(_columns(plain), _gates(plain)))
                kept = _column(pdk_name, "matched_free", KEPT)
                gates = _gates(kept)
                self.assertFalse(_over(_columns(kept), gates))
                cell = kept.finish()
                self.assertEqual(
                    techniques.covered_gates(
                        [cell.shapes], cell.shapes, [KEPT], kept._mosfets()
                    ),
                    [],
                )
                column = max(_columns(kept), key=lambda r: r.height)
                edges = sorted(
                    x for g in gates.values() for r in g for x in (r.x0, r.x1)
                )
                between = edges[0] < column.x0 and column.x1 < edges[-1]
                self.assertEqual(between, pdk_name == "gf180mcuD")

    def test_a_column_that_no_place_keeps_off_names_the_conflict(self) -> None:
        # T's x is the lower row's drain's, over a gate of the pair: the
        # choice can't hold, and the conflict says why.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                with self.assertRaises(ConstraintError) as raised:
                    _column(pdk_name, "matched_fixed", KEPT)
                text = str(raised.exception)
                self.assertIn("whichever of its options each choice", text)
                self.assertIn(f"{KEPT}: wire.T", text)
                self.assertIn("(option 1)", text)


class MatchingTest(unittest.TestCase):
    def test_what_the_statement_counts_is_what_the_matching_test_reads(self) -> None:
        self.assertEqual(techniques.COVERING, matching_program.METALS)
        self.assertEqual(techniques.EQUAL_METAL, matching_program.METAL)

    def test_the_drawn_cell_meets_the_matching_tests_same_metal(self) -> None:
        # Without the statement, T over one of M2's gates fails the same
        # metal; with it, nothing is over either member's gates.
        for pdk_name in _PDKS:
            for stated, held in (((), False), ((KEPT,), True)):
                with self.subTest(pdk=pdk_name, stated=bool(stated)):
                    layout = _column(pdk_name, "matched_free", *stated)
                    cell = layout.finish()
                    report = matching_program.report(
                        cell, layout.schematic.package, pdks.load(pdk_name)
                    )
                    (group,) = report.groups
                    (rule,) = (r for r in group.rules if r.rule == "same metal")
                    self.assertEqual(rule.passed, held)
                    if held:
                        self.assertEqual(rule.detail, "no metal over the gates")


def _lowered(
    pdk_name: str,
    graph: core.Graph,
    pins: dict[str, Shape],
    stated: bool,
    coverage: str = "none",
) -> Layout:
    """``graph``, with the same metal over M1 and M2 by ``coverage`` if
    ``stated``, lowered on the rows of ``_placed``, at ``pins``."""
    layout, _ = _placed(pdk_name)
    off = (core.SameMetal("off", ("M1", "M2"), coverage),) if stated else ()
    apply_lowering(layout, replace(graph, same_metals=off), pins)
    return layout


# The same metal over M1 and M2 by equal coverage, as `_lowered` states it.
_EQUAL_OFF = (core.SameMetal("off", ("M1", "M2"), "equal"),)


@contextlib.contextmanager
def _rooms_asked() -> Iterator[list[RoomRequest]]:
    """The rooms' requests of failed lowerings that the caller's side hands
    the program within it (`lowered.room_of`), as their rooms are asked for,
    each after it is asked."""
    asked: list[RoomRequest] = []
    room_of = lowered.room_of

    def asking(request: RoomRequest, run: Run | None = None) -> Room | None:
        found = room_of(request, run)
        asked.append(request)
        return found

    with mock.patch.object(lowered, "room_of", asking):
        yield asked


class BranchTest(unittest.TestCase):
    """The places that the lowering offers a shape that the differences
    don't keep off the members' gates, on gf180mcuD, where the pair's
    gates are from x = -2.78 to 2.78 um and y = 4.04 to 5.04 um."""

    # x's m2 track along the pair, from beyond its left end to beyond its
    # right, its y the solve's within its ends' windows.
    TRACK = core.Graph(
        (core.Pin("west", "west"), core.Pin("east", "east")),
        (core.Segment("track", "m2", "west", "east", "right"),),
    )

    @staticmethod
    def _track_pins(high: int) -> dict[str, Shape]:
        return {
            "west": Shape("m2", Rect(-4500, 4100, -4000, high), "x"),
            "east": Shape("m2", Rect(4000, 4100, 4500, high), "x"),
        }

    def test_a_track_along_the_gates_stands_below_or_above_them(self) -> None:
        # Without the statement the track stands as low as its windows let
        # it, over the gates; with it, above them, as below doesn't fit.
        for stated, over in ((False, True), (True, False)):
            layout = _lowered("gf180mcuD", self.TRACK, self._track_pins(6500), stated)
            (track,) = (s.rect for s in layout.cell.shapes if s.layer == "m2")
            self.assertEqual(_over([track], _gates(layout)), over)
            if stated:
                self.assertEqual(track.y0, 5040)
        with self.assertRaisesRegex(
            ConstraintError,
            r"track \(m2, x\), along the gates of M1 and M2 from x = -2.78 to "
            r"2.78 um, below or above them: one of its options 1 to 2 holds",
        ):
            _lowered("gf180mcuD", self.TRACK, self._track_pins(5100), True)

    # A via from m2 to m3 at p, over the pair's row, and an m3 wire from it
    # up to q: x's pads beside M2's first gate, on one of its sides.
    PAD = core.Graph(
        (
            core.Pin("p", "p"),
            core.Pin("q", "q"),
            core.Via("v", "m2", "m3", at="p"),
        ),
        (core.Segment("rise", "m3", "v", "q", "up"),),
    )

    @staticmethod
    def _pad_pins(right: int) -> dict[str, Shape]:
        return {
            "p": Shape("m2", Rect(0, 4300, right, 4900), "x"),
            "q": Shape("m3", Rect(0, 7000, right, 7600), "x"),
        }

    def test_a_pad_stands_on_a_side_of_each_gate(self) -> None:
        # Without the statement the pads stand as far left as their window
        # lets them, over M2's first gate; with it, right of it, as left of
        # it, below and above don't fit.
        for stated, over in ((False, True), (True, False)):
            layout = _lowered("gf180mcuD", self.PAD, self._pad_pins(2000), stated)
            pads = [s.rect for s in layout.cell.shapes if s.net == "x"]
            self.assertEqual(_over(pads, _gates(layout)), over)
        with self.assertRaisesRegex(
            ConstraintError,
            r"off M2's gate at x = 0.26 to 1.26 um, on one of its sides",
        ):
            _lowered("gf180mcuD", self.PAD, self._pad_pins(1300), True)


class EqualTest(unittest.TestCase):
    """Equal coverage on gf180mcuD, where the pair's gates are 1 um square,
    M1's from x = -2.78 to -1.78 and -1.26 to -0.26 um, M2's from 0.26 to
    1.26 and 1.78 to 2.78 um, all from y = 4.04 to 5.04 um."""

    # Two m3 columns of x across the pair: a's x fixed by its windows,
    # over M1's first gate, and b's free across M2's gates, the solve's.
    COLUMNS = core.Graph(
        (
            core.Pin("pa", "pa"),
            core.Pin("qa", "qa"),
            core.Pin("pb", "pb"),
            core.Pin("qb", "qb"),
        ),
        (
            core.Segment("a", "m3", "pa", "qa", "up"),
            core.Segment("b", "m3", "pb", "qb", "up"),
        ),
    )

    @staticmethod
    def _columns_pins(b0: int, b1: int) -> dict[str, Shape]:
        """The columns' ends, windows within the pair's row, which move with
        the row: the decide pass frees every gap, the pinned too, and a
        crossing that only pinned gaps prove is kept off (decisions/
        routing.md, "The lowering's input, the IR and the statements,
        ..."). The window below is as tall as the m3 that lands on it, 0.28
        um, from the row's bottom, below its gates, and the one above stands
        above them."""
        _, native = _placed("gf180mcuD")
        pair = next(r for r in native.rows if r.declaration.name == "pair").envelope
        below, above = (pair.y0, pair.y0 + 280), (pair.y1 - 300, pair.y1)
        assert below[0] < 4040 and 5040 <= above[0], pair
        return {
            "pa": Shape("m3", Rect(-2500, below[0], -2220, below[1]), "x"),
            "qa": Shape("m3", Rect(-2500, above[0], -2220, above[1]), "x"),
            "pb": Shape("m3", Rect(b0, below[0], b1, below[1]), "x"),
            "qb": Shape("m3", Rect(b0, above[0], b1, above[1]), "x"),
        }

    def test_the_solve_places_a_column_for_the_same_share(self) -> None:
        # a covers 0.28 um of M1's first gate, 14 % of M1's gate area.
        # Without the statement b stands as far left as its windows let it,
        # over 0.02 um of M2's first gate, 1 %; with it, over as much of
        # M2's as a covers of M1's, within 1 %.
        pins = self._columns_pins(0, 3000)
        plain = _lowered("gf180mcuD", self.COLUMNS, pins, False)
        share = _shares(plain, "m3")
        self.assertAlmostEqual(share["M1"], 0.14)
        self.assertAlmostEqual(share["M2"], 0.01)
        equal = _lowered("gf180mcuD", self.COLUMNS, pins, True, "equal")
        share = _shares(equal, "m3")
        self.assertAlmostEqual(share["M1"], 0.14)
        self.assertLessEqual(abs(share["M2"] - share["M1"]), 0.01 + 1e-12)
        shapes = equal.cell.shapes
        self.assertEqual(
            techniques.covered_gates([shapes], shapes, [EQUAL], equal._mosfets()), []
        )
        # The matching test's own measure agrees, and fails the plain one.
        for layout, held in ((plain, False), (equal, True)):
            report = matching_program.report(
                layout.cell, layout.schematic.package, pdks.load("gf180mcuD")
            )
            (group,) = report.groups
            (rule,) = (r for r in group.rules if r.rule == "same metal")
            self.assertEqual(rule.passed, held)

    # The columns' ends, windows at absolute places below the pair's row and
    # above it, a's over M1's side and b's over M2's, and wide across, so
    # that their x is the solve's: only the rows' pinned gaps would prove
    # that a column crosses the pair's gates, which the discovery problem,
    # every gap free, doesn't (decisions/routing.md, "The lowering's input,
    # the IR and the statements, ...").
    ABSOLUTE = {
        name: Shape("m3", Rect(x0, y0, x0 + 2200, y0 + 600), "x")
        for name, x0, y0 in (
            ("pa", -2500, 3000),
            ("qa", -2500, 6000),
            ("pb", 800, 3000),
            ("qb", 800, 6000),
        )
    }

    def test_a_crossing_that_only_pinned_gaps_prove_is_kept_off(self) -> None:
        # The columns of ABSOLUTE are kept off the gates in every pass, the
        # draw pass on its pinned rows too: neither covers a gate. That no
        # pass finds a crossing is the keep-off's, which its crate's tests
        # hold (keep_off_tests.rs).
        equal = _lowered("gf180mcuD", self.COLUMNS, self.ABSOLUTE, True, "equal")
        share = _shares(equal, "m3")
        self.assertEqual((share["M1"], share["M2"]), (0, 0))

    def test_the_room_keeps_off_a_crossing_that_only_pinned_gaps_prove(self) -> None:
        # The constraints that lowering the columns of ABSOLUTE would state
        # on the rows as placed, for the room that they need (`room`), which
        # find the crossings in the discovery problem, not on the pinned
        # rows, as the passes' tests hold of the crate (passes_tests.rs): a
        # room.
        layout, _ = _placed("gf180mcuD")
        graph = replace(self.COLUMNS, same_metals=_EQUAL_OFF)
        self.assertIsNotNone(lowered.room(layout.snapshot(), graph, self.ABSOLUTE))

    def test_a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove(
        self,
    ) -> None:
        # The pair's rows in a frame beside another, the columns of ABSOLUTE
        # with c and d, which windows in the pair's row hold over M1's gates
        # and beyond M2's, so that no place gives the members one share: the
        # lowering fails, with the crossings that it found in the discovery
        # problem, c's, which its failure holds, and the room that it
        # reports on frames side by side, a request of its own that holds
        # them, is built again with the orders that it stated, here one of b
        # and d, which its failure is given here as a drawing step's would
        # hold those that it leaves open; that the rebuild keeps a and b off
        # the gates is the crate `assembly`'s (assembly_tests.rs).
        pdk = matched_pair_case.drawn_cuts_pdk("gf180mcuD")
        layout = Layout(matched_pair_case.block(pdk, moderate_match, "kept"), pdk)
        native = layout.place_declarations(
            case_drawing.frames(
                case_drawing.frame(
                    "pair",
                    case_drawing.transistors("pair", "M1", "M2", sd="down"),
                    case_drawing.taps("vss", "vss"),
                    gaps=[0],
                ),
                case_drawing.frame(
                    "beside",
                    case_drawing.transistors("lower", "M3", sd="up"),
                    case_drawing.taps("beside", "vss"),
                    gaps=[0],
                ),
                gaps=[1000],
                align="top",
            )
        )
        pair = next(r for r in native.rows if r.declaration.name == "pair").envelope
        _, alone = _placed("gf180mcuD")
        was = next(r for r in alone.rows if r.declaration.name == "pair").envelope
        absolute = {
            name: Shape(
                s.layer, s.rect.moved(pair.x0 - was.x0, pair.y0 - was.y0), s.net
            )
            for name, s in self.ABSOLUTE.items()
        }
        within = {
            name: Shape("m3", Rect(x0, y0, x0 + 280, y1), "x")
            for name, x0, y0, y1 in (
                ("pc", -1220, pair.y0, pair.y0 + 280),
                ("qc", -1220, pair.y1 - 300, pair.y1),
                ("pd", 3000, pair.y0, pair.y0 + 280),
                ("qd", 3000, pair.y1 - 300, pair.y1),
            )
        }
        graph = core.Graph(
            (
                *self.COLUMNS.nodes,
                *(core.Pin(name, name) for name in within),
            ),
            (
                *self.COLUMNS.segments,
                core.Segment("c", "m3", "pc", "qc", "up"),
                core.Segment("d", "m3", "pd", "qd", "up"),
            ),
            same_metals=_EQUAL_OFF,
        )
        order = left_to_right(["b", "d"])
        first = lowered.first

        def stated(request: Request, run: Run | None = None) -> Drawn | Decision:
            try:
                return first(request, run)
            except ConstraintError as error:
                error.orders = (order,)
                raise

        with (
            mock.patch.object(lowered, "first", stated),
            _rooms_asked() as asked,
            self.assertRaises(ConstraintError) as raised,
        ):
            apply_lowering(layout, graph, {**absolute, **within}, widen=False)
        crossings = raised.exception.crossings
        assert crossings is not None
        self.assertEqual({c.owner for c in crossings}, {"c"})
        # The room is a request of its own, asked for when it is first read.
        self.assertEqual(asked, [])
        _ = raised.exception.room
        (request,) = asked
        self.assertEqual((request.orders, request.crossings), ((order,), crossings))

    # BranchTest's pins of v, p's window in M2's band as tall as gf180mcuD's
    # m2 pad at one cut, 0.28 um, so that the via's y is fixed, and wide, so
    # that its x is the solve's: at one cut its pads cross the band, their
    # overlap with the gates in y fixed, but a room of two cuts makes them
    # taller or wider, and the decide pass's discovery problem bounds them
    # by all their rooms, where they cross no band.
    FIXED_PAD = {
        "p": Shape("m2", Rect(0, 4300, 2000, 4580), "x"),
        "q": Shape("m3", Rect(0, 7000, 2000, 7600), "x"),
    }

    def test_the_room_finds_the_crossings_that_the_decide_pass_finds(self) -> None:
        # BranchTest's via v at FIXED_PAD under equal coverage: the room that
        # the request needs, and the drawing. The room reads the crossings
        # in the decide pass's discovery problem, not at one cut, and finds
        # those that the decide pass finds, as the passes' tests hold of the
        # crate (passes_tests.rs, assembly_tests.rs).
        layout, _ = _placed("gf180mcuD")
        graph = replace(BranchTest.PAD, same_metals=_EQUAL_OFF)
        pins = self.FIXED_PAD
        self.assertIsNotNone(lowered.room(layout.snapshot(), graph, pins))
        apply_lowering(layout, graph, pins)
        share = _shares(layout, "m2")
        self.assertAlmostEqual(share["M1"], share["M2"])

    def test_a_failed_decide_pass_reports_the_room_by_its_crossings(self) -> None:
        # v at FIXED_PAD, and x's m2 track w, 4 um wide, which an order holds
        # between the pair's row and vss's, whose gap the rows pin at 0: the
        # single-cut pass, every gap free, holds, and the decide pass, the
        # pinned gap held, fails, with the crossings that it found, none,
        # which its failure holds. The room that the error reports, a
        # request of its own that holds them, reads the single-cut pass's
        # constraints, every via one cut, as designed, but with the
        # crossings that the decide pass found, rather than the single-cut
        # pass's own, which v's pads are among, as the assembly's tests hold
        # of the crate (assembly_tests.rs).
        layout, native = _placed("gf180mcuD")
        graph = core.Graph(
            (*BranchTest.PAD.nodes, core.Pin("w0", "w0"), core.Pin("w1", "w1")),
            (*BranchTest.PAD.segments, core.Segment("w", "m2", "w0", "w1", "right")),
            orders=(SpatialOrder("top_to_bottom", ("row.pair", "w", "row.vss")),),
            widths=(core.Width("wide", ("x",), 4000, ("m2",)),),
            same_metals=_EQUAL_OFF,
        )
        pins = {
            **self.FIXED_PAD,
            "w0": Shape("m2", Rect(-12000, -4000, -8000, 12000), "x"),
            "w1": Shape("m2", Rect(8000, -4000, 12000, 12000), "x"),
        }
        with _rooms_asked() as asked, self.assertRaises(ConstraintError) as raised:
            apply_lowering(layout, graph, pins, objects_of(native), widen=False)
        self.assertEqual(raised.exception.crossings, frozenset())
        # The room is a request of its own, asked for when it is first read.
        self.assertIsNotNone(raised.exception.room)
        (request,) = asked
        self.assertEqual(request.crossings, frozenset())

    def test_shares_that_no_place_matches_name_the_conflict(self) -> None:
        # b's windows beyond M2's gates: nothing covers M2's, while a covers
        # M1's, wherever b stands.
        with self.assertRaises(ConstraintError) as raised:
            _lowered(
                "gf180mcuD", self.COLUMNS, self._columns_pins(3000, 3500), True, "equal"
            )
        text = str(raised.exception)
        self.assertIn(
            "off: m3 over M1's and M2's gates, their shares of their gate area "
            "within 1 % of each other",
            text,
        )
        self.assertIn("wherever the routing stands: M1's 14 %, M2's 0 %", text)

    def test_a_track_along_every_members_gates_covers_them_alike(self) -> None:
        # The track along the pair covers each of its gates over the same
        # height, wherever it stands in y: equal coverage leaves it over
        # them, as low as its windows let it, where none keeps it above.
        layout = _lowered(
            "gf180mcuD", BranchTest.TRACK, BranchTest._track_pins(6500), True, "equal"
        )
        (track,) = (s.rect for s in layout.cell.shapes if s.layer == "m2")
        self.assertTrue(_over([track], _gates(layout)))
        share = _shares(layout, "m2")
        self.assertGreater(share["M1"], 0)
        self.assertAlmostEqual(share["M1"], share["M2"])


class KeepOffTest(unittest.TestCase):
    def test_other_nets_routing_stays_off_the_gates_within_the_rule(self) -> None:
        # x's column, which stands over a gate of the pair where the group
        # asks for nothing of it, stands off them where it asks for no
        # unrelated conductors: each member's gates under x's metal within
        # 1 % of their area, as the matching test measures it.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                plain = _column(
                    pdk_name, "matched_free", placed=_unrelated(pdk_name, precise=False)
                )
                self.assertTrue(_over(_columns(plain), _gates(plain)))
                kept = _column(pdk_name, "matched_free", placed=_unrelated(pdk_name))
                self.assertTrue(all(s <= 0.01 for s in _x_shares(kept).values()))
                cell = kept.finish()
                report = matching_program.report(
                    cell, kept.schematic.package, pdks.load(pdk_name)
                )
                (group,) = report.groups
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertTrue(rule.passed, rule.detail)
                self.assertEqual(list(group.waivers), [])

    def test_a_column_that_no_place_keeps_off_names_the_conflict(self) -> None:
        for pdk_name in _PDKS:
            with (
                self.subTest(pdk=pdk_name),
                self.assertRaises(ConstraintError) as raised,
            ):
                _column(pdk_name, "matched_fixed", placed=_unrelated(pdk_name))
            self.assertIn(
                "no unrelated conductors over M1/M2: wire.T", str(raised.exception)
            )

    def test_the_waiver_lets_the_routing_cross_and_is_reported(self) -> None:
        # Allowed, x's column stands over the gate where its contact puts
        # it; the matching test measures the group as before and reports
        # the waiver with it, which the sign-off table names.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _unrelated(pdk_name)
                layout.state(layout_lib.allow_unrelated_conductors("M2", "M1", why=WHY))
                graph = graph_texts.read(_kept("matched_fixed"))
                apply_lowering(layout, graph, native.pins, objects_of(native))
                self.assertTrue(_over(_columns(layout), _gates(layout)))
                cell = layout.finish()
                report = matching_program.report(
                    cell, layout.schematic.package, pdks.load(pdk_name)
                )
                (group,) = report.groups
                self.assertEqual(
                    [(w.drawing, w.why) for w in group.waivers], [("", WHY)]
                )
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertFalse(rule.passed)


def _toy_first() -> lowering_pb2.Request:
    """The hand-written drawing request's first request
    (testdata/drawing.txtpb), on sky130A, unfinished."""
    drawing = text_format.Parse(
        (Path(__file__).parent / "testdata" / "drawing.txtpb").read_text(),
        lowering_pb2.Drawing(),
    )
    first = drawing.first
    first.rules.CopyFrom(pdks.load("sky130A").descriptor)
    first.placed.frozen = False
    return first


class PlacedGatesTest(unittest.TestCase):
    """The keep-off of a placed block's matched gates and the layers that it
    counts (decisions/routing.md, "The lowering keeps other nets' routing
    off a placed block's matched gates, ..."), apart from the tests above,
    which read the matching test's report."""

    def test_the_lowering_counts_the_conductors_that_the_matching_test_counts(
        self,
    ) -> None:
        self.assertEqual(statements.COVERING, matching_program.METALS)
        self.assertEqual(statements.UNDER_COVERING, matching_program.UNDER_METALS)

    def test_one_predicate_selects_what_the_matching_tests_rules_read(self) -> None:
        # The same metal reads its metals of every net; no unrelated
        # conductors its metals, and its conductors below them of a net, of
        # other nets than the member's own (Measured's `metal` and `under`,
        # `unrelated_conductors`).
        own = {"a", "g"}
        layers = (*matching_program.METALS, *matching_program.UNDER_METALS, "nwell")
        for layer in (*layers, "contact"):
            for net in ("", "x", "a"):
                with self.subTest(layer=layer, net=net):
                    self.assertEqual(
                        statements.counts_over_gate(layer, net),
                        layer in matching_program.METALS,
                    )
                    read = layer in matching_program.METALS or (
                        layer in matching_program.UNDER_METALS and bool(net)
                    )
                    self.assertEqual(
                        statements.counts_over_gate(layer, net, own),
                        read and net not in own,
                    )

    def test_the_lowering_and_finish_refuse_one_fixture(self) -> None:
        # Another net's m1, drawn before the routing in the middle of M1's
        # first gate, which no routing moves: under coverage "none", the
        # lowering refuses it where the drawing stands it, and `finish`'s
        # check of the same metal refuses it too, by one predicate.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name)
                gate = min(_gates(layout)["M1"], key=lambda r: (r.x0, r.y0))
                cx, cy = (gate.x0 + gate.x1) // 2, (gate.y0 + gate.y1) // 2
                layout.cell.add(
                    "m1",
                    Rect(cx - 50, cy - 50, cx + 50, cy + 50),
                    "x",
                    cell_pb2.Shape.BLOCK,
                )
                found = techniques.covered_gates(
                    [layout.cell.shapes], layout.cell.shapes, [KEPT], layout._mosfets()
                )
                self.assertEqual(len(found), 1)
                self.assertIn("m1 of x over", found[0])
                self.assertIn("of M1's gate area", found[0])
                with self.assertRaises(layout_lib.LayoutError) as raised:
                    _column(pdk_name, "matched_free", KEPT, placed=(layout, native))
                text = str(raised.exception)
                self.assertIn("a shape (m1, x) at", text)
                self.assertIn("drawn before the routing, stands over M1's gate", text)

    def test_the_program_refuses_a_waiver_by_paths_of_no_recorded_group(self) -> None:
        # The rows record XC's group XC:M1/M2; a waiver by its members'
        # paths that names part of it, or names devices both ways, is
        # refused by the shared check (statements.rs's
        # `matched_statement_problem`), in the program's result.
        for members, words in (
            (
                ("XC/M1", "XC/M3"),
                "its devices aren't all the members of one matched group of a "
                "block that the rows of cells place that asks for no unrelated "
                "conductors (those that do: XC:M1/M2)",
            ),
            (("XC/M1", "M2"), "names M2 by their names and XC/M1 by their paths"),
        ):
            with self.subTest(members=members):
                first = _toy_first()
                del first.graph.orders[:]
                group = first.placed.native_rows.matched_groups.add(
                    group="XC:M1/M2",
                    members=["XC/M1", "XC/M2"],
                    no_unrelated_conductors=True,
                )
                for member, x in (("XC/M1", 0), ("XC/M2", 1000)):
                    held = group.held.add(
                        member=member,
                        nets=["g", "s", "vss"],
                        instance="XC",
                        row="upper",
                    )
                    held.channels.add(x0=x, y0=200, x1=x + 500, y1=700)
                waiver = first.stated.add().allow_unrelated_conductors
                waiver.members[:] = members
                waiver.why = "the parent's strap crosses"
                result = lowered.result_of(lowering_pb2.LoweringRequest(first=first))
                self.assertIn(words, result.failure.refused.text)


if __name__ == "__main__":
    unittest.main()
