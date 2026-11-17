"""A picture's statement of the same metal over a matched group's gates,
`same_metal(*members, coverage=...)`: refused as written where it can't
mean anything, and by the layout where its members aren't a group that
asks for the same metal; checked by expand against the picture, which
shows no gate; held by the lowering, which with coverage "none" keeps its
metal off the members' gates, choosing a place for a column that crosses
them, and with "equal" places what crosses them so that each member's
share under it is the same, or names the conflict where none holds; and
checked by finish against the drawn cell, as the matching test then
measures it."""

from __future__ import annotations

import contextlib
import functools
import unittest
from collections.abc import Iterator, Sequence
from dataclasses import replace
from unittest import mock

from ic.ledare import units
from ic.ledare.layout import layout as layout_lib
from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    frame,
    row,
    tap,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowered import Run, apply_lowering, objects_of
from ic.ledare.layout.routing.lowering.metric import ConstraintError, Room
from ic.ledare.layout.routing.lowering.request import Request, RoomRequest
from ic.ledare.layout.routing.lowering.results import Decision, Drawn
from ic.ledare.layout.routing.orders import SpatialOrder, left_to_right
from ic.ledare.layout.routing.pictures import (
    PictureError,
    Stated,
    draw,
    expand,
    parse,
    same_metal,
)
from ic.ledare.layout.routing.pictures.expansion import Expansion
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.schematic.intents import minimal_match, moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout
from ic.ledare.signoff.matching import matching, matching_measures

_PDKS = ("gf180mcuD", "sky130A")

# x rises from the lower row's drain, accessed up, beside it on T, over
# the pair, a matched group, to the top edge. Nothing but the access's
# order places T: its x is the solve's, by T's wire length.
FREE = """
                          T
top                       ↑
                          ║@x
pair    [ a.sd+g @a       ║   b.sd+g @b ]  # M1 M2
        [ vss.sd↓         ║             ]
vss     [────── @vss ─────║─────────────]
              x.sd↑ •━━━━━•
lower   [ x.sd+g vss.sd↑                ]  # M3
"""

# T rises from the lower row's drain where it stands, its x the access's.
FIXED = """
                       T
top                    ↑
                       ║@x
pair    [ a.sd+g @a    ║   b.sd+g @b ]  # M1 M2
        [ vss.sd↓      ║             ]
vss     [────── @vss ──║─────────────]
                       • x.sd↑
lower   [ x.sd+g vss.sd↑             ]  # M3
"""

# What the statement asks of the picture.
ASKS = (
    "no metal of any net over the gates of M1 and M2, in pair, which the "
    "lowering keeps its metal off"
)


def _block(pdk: pdks.Pdk, *, matched: bool = True) -> Block:
    """M1 and M2, diodes of two fingers each, a matched group from the
    moderate preset up, which asks for the same metal (or, unmatched, the
    minimal preset, which doesn't), and M3, a diode of one finger. Their
    fingers are 1 um long, so that a column fits between two gates on
    gf180mcuD, over a contact, and on sky130A doesn't."""
    core = pdk.device_class("core")
    pair = core.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    netlist.add(
        "M3", core.nmos(w=units.um(2), l=units.um(1)), d="x", g="x", s="vss", b="vss"
    )
    netlist.add_intents(*(moderate_match if matched else minimal_match)(("M1", "M2")))
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
    return netlist.build("kept" if matched else "unkept", ports)


@functools.cache
def _pdk(pdk_name: str) -> pdks.Pdk:
    """The PDK that the pair is drawn on: `fixture_pdk`'s, and on sky130A
    as a PDK that holds no figure for a matched device's cuts draws them, as
    its li at TCONOVLP's figure, 0.41 um wide, reaches over the edges of
    gates 1 um long (decisions/rows.md, "A matched device's contacts are
    enclosed by the PDK's figure on every side, ..."), where the metal that
    the routing keeps off them is the subject."""
    pdk = fixture_pdk(pdk_name)
    if pdk_name != "sky130A":
        return pdk
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.matched_cuts.Clear()
    descriptor.signoff.matched_cuts.unchecked.reason = "drawn as any other's"
    return pdks.Pdk(descriptor)


def _placed(pdk_name: str, *, matched: bool = True) -> tuple[Layout, NativeRows]:
    pdk = _pdk(pdk_name)
    layout = Layout(_block(pdk, matched=matched), pdk)
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[0, 1000],
    )
    return layout, native


def _expanded(text: str, stated: Sequence[Stated], native: NativeRows) -> Expansion:
    return expand(parse(text), native, name="kept", techniques=stated)


def _drawn(pdk_name: str, text: str, stated: Sequence[Stated]) -> Layout:
    layout, native = _placed(pdk_name)
    draw(layout, _expanded(text, stated, native), native)
    return layout


def _gates(layout: Layout) -> dict[str, list[Rect]]:
    return techniques.gates(
        layout.cell.shapes, same_metal("M1", "M2", coverage="none"), layout._mosfets()
    )


def _columns(layout: Layout) -> list[Rect]:
    """x's m3, T."""
    return [s.rect for s in layout.cell.shapes if s.net == "x" and s.layer == "m3"]


def _over(rects: Sequence[Rect], gates: dict[str, list[Rect]]) -> bool:
    return any(r.overlaps(g) for r in rects for c in gates.values() for g in c)


KEPT = [same_metal("M1", "M2", coverage="none")]
EQUAL = [same_metal("M1", "M2", coverage="equal")]


class DeclarationTest(unittest.TestCase):
    def test_a_declaration_names_what_it_states(self) -> None:
        for coverage in techniques.COVERAGES:
            self.assertEqual(
                str(same_metal("M1", "M2", coverage=coverage)),
                f'same_metal("M1", "M2", coverage="{coverage}")',
            )

    def test_a_declaration_that_means_nothing_is_refused(self) -> None:
        for members, coverage, message in (
            (("M1",), "none", "at least two devices"),
            (("M1", "M1"), "none", "at least two devices"),
            (("M1", "M2", "M1"), "none", "names M1 twice"),
            (("M1", ""), "none", "name each member"),
            (("M1", "M2"), "some", "coverage='some': say \"none\""),
        ):
            with self.subTest(members=members, coverage=coverage):
                with self.assertRaisesRegex(PictureError, message):
                    same_metal(*members, coverage=coverage)
                with self.assertRaisesRegex(LayoutError, message):
                    layout_lib.same_metal(*members, coverage=coverage)

    def test_the_layout_refuses_members_that_arent_a_group_asking_for_it(
        self,
    ) -> None:
        for matched, members, message in (
            (True, ("M1", "M9"), "M9 is not a MOSFET of kept_"),
            (True, ("M1", "M3"), "M1 and M3 aren't a matched group of kept_"),
            (False, ("M1", "M2"), "doesn't ask for the same metal"),
        ):
            with self.subTest(members=members):
                layout, _ = _placed("gf180mcuD", matched=matched)
                with self.assertRaisesRegex(LayoutError, message):
                    layout.state(layout_lib.same_metal(*members, coverage="none"))


class ExpandTest(unittest.TestCase):
    def test_members_in_the_rows_hold_and_what_crosses_them_is_listed(self) -> None:
        _, native = _placed("gf180mcuD")
        (verdict,) = _expanded(FREE, KEPT, native).techniques
        self.assertEqual(verdict.problems, ())
        self.assertEqual(verdict.asks, ASKS)
        self.assertEqual(
            verdict.facing,
            ("within pair's brackets: x's m3 column at L3C27",),
        )

    def test_equal_coverage_asks_for_the_same_share(self) -> None:
        _, native = _placed("gf180mcuD")
        (verdict,) = _expanded(FREE, EQUAL, native).techniques
        self.assertEqual(verdict.problems, ())
        self.assertEqual(
            verdict.asks,
            "the same share of the gates of M1 and M2, in pair, under each "
            "metal, which the lowering places the columns and tracks across them "
            "for",
        )

    def test_a_member_in_no_row_is_named(self) -> None:
        # M3 is in the lower row, not M9's; the layout refuses M9 itself,
        # but the picture is checked first.
        _, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(
            PictureError,
            r"same_metal\(\"M1\", \"M9\", coverage=\"none\"\): M9 is in no row",
        ):
            _expanded(FREE, [same_metal("M1", "M9", coverage="none")], native)


class LoweringTest(unittest.TestCase):
    def test_the_lowering_keeps_a_column_off_the_gates(self) -> None:
        # Without the statement, T stands as near the access as its order
        # lets it, over a gate of the pair; with it, off them: between two
        # gates on gf180mcuD, where a column fits over a contact, and beyond
        # the pair's last gate on sky130A, where none fits between two.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                plain = _drawn(pdk_name, FREE, [])
                self.assertTrue(_over(_columns(plain), _gates(plain)))
                kept = _drawn(pdk_name, FREE, KEPT)
                gates = _gates(kept)
                self.assertFalse(_over(_columns(kept), gates))
                cell = kept.finish()
                self.assertEqual(
                    techniques.covered_gates(
                        cell.shapes, cell.shapes, KEPT, kept._mosfets()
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
                    _drawn(pdk_name, FIXED, KEPT)
                text = str(raised.exception)
                self.assertIn("whichever of its options each choice", text)
                self.assertIn('same_metal("M1", "M2", coverage="none"): wire.T', text)
                self.assertIn("(option 1)", text)


class MatchingTest(unittest.TestCase):
    def test_what_the_statement_counts_is_what_the_matching_test_reads(self) -> None:
        self.assertEqual(techniques.COVERING, matching_measures.METALS)
        self.assertEqual(techniques.EQUAL_METAL, matching_measures.METAL)

    def test_the_drawn_cell_meets_the_matching_tests_same_metal(self) -> None:
        # Without the statement, T over one of M2's gates fails the same
        # metal; with it, nothing is over either member's gates.
        for pdk_name in _PDKS:
            for stated, held in (([], False), (KEPT, True)):
                with self.subTest(pdk=pdk_name, stated=bool(stated)):
                    layout = _drawn(pdk_name, FREE, stated)
                    cell = layout.finish()
                    report = matching.report(cell, layout.schematic.package, pdk_name)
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


def _shares(layout: Layout, layer: str) -> dict[str, float]:
    """M1's and M2's shares of their gate area under ``layer``."""
    shapes = layout.cell.shapes
    return techniques.shares(_gates(layout), shapes, layer)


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
        authored_routing.md, "The lowering's input, the IR and the
        statements, ..."). The window below is as tall as the m3 that lands
        on it, 0.28 um, from the row's bottom, below its gates, and the one
        above stands above them."""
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
            techniques.covered_gates(shapes, shapes, EQUAL, equal._mosfets()), []
        )
        # The matching test's own measure agrees, and fails the plain one.
        for layout, held in ((plain, False), (equal, True)):
            measured = matching_measures.Measured(layout.cell, layout.schematic.package)
            members = [
                matching_measures.Member(m, measured.by_device[("", m)], frozenset())
                for m in ("M1", "M2")
            ]
            rule, _ = matching_measures.same_metal(
                members, matching_measures.metal_over(members, measured)
            )
            self.assertEqual(rule.passed, held)

    # The columns' ends, windows at absolute places below the pair's row and
    # above it, a's over M1's side and b's over M2's, and wide across, so
    # that their x is the solve's: only the rows' pinned gaps would prove
    # that a column crosses the pair's gates, which the discovery problem,
    # every gap free, doesn't (decisions/authored_routing.md, "The
    # lowering's input, the IR and the statements, ...").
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
        # them, is built again with the orders that it stated, here one of
        # b and d, which its failure is given here as a picture's would hold
        # those that it leaves open; that the rebuild keeps a and b off the
        # gates is the crate `assembly`'s (assembly_tests.rs).
        pdk = _pdk("gf180mcuD")
        layout = Layout(_block(pdk), pdk)
        native = layout.place_frames(
            frame(
                "pair",
                row("M1 M2", name="pair", sd="down"),
                tap("vss", name="vss"),
                gaps=[0],
            ),
            frame(
                "beside",
                row("M3", name="lower", sd="up"),
                tap("vss", name="beside"),
                gaps=[0],
            ),
            gaps=[1000],
            align="top",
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
            apply_lowering(
                layout,
                graph,
                pins,
                objects_of(native),
                widen=False,
            )
        self.assertEqual(raised.exception.crossings, frozenset())
        # The room is a request of its own, asked for when it is first read.
        self.assertIsNotNone(raised.exception.room)
        (request,) = asked
        self.assertEqual(request.crossings, frozenset())

    def test_shares_that_no_place_matches_name_the_conflict(self) -> None:
        # b's windows beyond M2's gates: nothing covers M2's, while a
        # covers M1's, wherever b stands.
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


class FinishTest(unittest.TestCase):
    def test_finish_refuses_shares_that_metal_drawn_after_the_routing_parts(
        self,
    ) -> None:
        # The same with equal coverage: the m4 over one of M2's gates leaves
        # M2's share of m4 50 %, M1's none.
        layout = _drawn("gf180mcuD", FREE, EQUAL)
        layout.finish()
        layout = _drawn("gf180mcuD", FREE, EQUAL)
        gate = _gates(layout)["M2"][0]
        layout.add("m4", gate, "a")
        with self.assertRaisesRegex(
            LayoutError,
            r'same_metal\("M1", "M2", coverage="equal"\): m4 over 50 % of M2\'s, 0 % '
            "of M1's gate area, 50 % apart, past 1 %",
        ):
            layout.finish()

    def test_finish_refuses_metal_drawn_over_a_gate_after_the_routing(self) -> None:
        # An m4 rectangle of a over M2's first gate, drawn after the
        # picture: the lowering didn't draw it, finish names it.
        layout = _drawn("gf180mcuD", FREE, KEPT)
        gate = _gates(layout)["M2"][0]
        layout.add("m4", gate, "a")
        with self.assertRaisesRegex(
            LayoutError,
            r'same_metal\("M1", "M2", coverage="none"\): m4 of a over 50 % of '
            "M2's gate area",
        ):
            layout.finish()


if __name__ == "__main__":
    unittest.main()
