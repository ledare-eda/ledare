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
from typing import Any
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
from ic.ledare.layout.routing.lowered import apply_lowering
from ic.ledare.layout.routing.lowering import assembly, keep_off, passes, results
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.keep_off import (
    Gate,
    _covered_equally,
    _crossing,
    _propagated,
    _ruled_out,
    check_kept_off,
)
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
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


def _off(
    variable: str, x0: int, x1: int, half: int, word: str
) -> list[tuple[Difference, ...]]:
    """The options of keeping a footprint ``half`` nm either side of
    ``variable`` off a gate from ``x0`` to ``x1`` nm along x: left of it,
    or right of it, each named with ``word``."""
    return [
        ((variable, "$zero", half - x0, f"{word} left of {x0}..{x1}", ()),),
        (("$zero", variable, x1 + half, f"{word} right of {x0}..{x1}", ()),),
    ]


def _between(c: Constraints, name: str, low: int, high: int) -> None:
    c.add("$zero", name, low, f"{name} from {low}")
    c.add(name, "$zero", -high, f"{name} up to {high}")


class PropagationTest(unittest.TestCase):
    """The choices propagate over the differences before the solve, in
    rounds (lowering's ``_propagated``)."""

    def test_a_taken_option_rules_out_anothers_in_a_later_round(self) -> None:
        # v can only stand right of its gate, which the first round takes;
        # w, held 500 nm right of v, could stand left of its own gate as
        # the differences stand, but not once v is right of the first: the
        # second round takes w's right.
        c = Constraints(5)
        _between(c, "v", 300, 1600)
        _between(c, "w", 300, 3500)
        c.add("v", "w", 500, "w after v")
        first = _off("v", 260, 1260, 150, "v")
        second = _off("w", 1780, 2780, 150, "w")
        self.assertFalse(_ruled_out(c, second[0][0:1]))
        left, conflict = _propagated(
            c, [(first, "v off", "v"), (second, "w off", "w")], False
        )
        self.assertIsNone(conflict)
        self.assertEqual(left, [[1], [1]])

    def test_a_choice_that_a_taken_option_leaves_none_names_what_it_took(
        self,
    ) -> None:
        # As above, w held below 2500 nm: right of its gate never fits, and
        # left of it no longer does once v is right of the first; the
        # conflict shows v's choice, which w's left takes from.
        c = Constraints(5)
        _between(c, "v", 300, 1600)
        _between(c, "w", 300, 2500)
        c.add("v", "w", 500, "w after v")
        first = _off("v", 260, 1260, 150, "v")
        second = _off("w", 1780, 2780, 150, "w")
        _, conflict = _propagated(
            c, [(first, "v off", "v"), (second, "w off", "w")], False
        )
        assert conflict is not None
        text = str(ConstraintError.of(conflict))
        for line in (
            "w left of 1780..2780: w <= 1.63 um (option 1)",
            "w right of 1780..2780: w >= 2.93 um (option 2)",
            "w up to 2500: w <= 2.5 um",
            "w after v: w >= v + 0.5 um",
            "v left of 260..1260: v <= 0.11 um (option 1)",
            "v right of 260..1260: v >= 1.41 um (option 2)",
            "v from 300: v >= 0.3 um",
            "w off: one of its options 1 to 2 holds",
            "v off: one of its options 1 to 2 holds",
        ):
            self.assertIn(line, text)

    def test_options_taken_together_that_contradict_name_their_cycle(
        self,
    ) -> None:
        # v can only stand right of its gate and w only left of it, which
        # one round takes both of; but w stands at most 1 um left of v, so
        # the two contradict, in a cycle through both choices' options.
        c = Constraints(5)
        _between(c, "v", 300, 1600)
        _between(c, "w", -1000, 1000)
        c.add("v", "w", -1000, "w at most 1 um left of v")
        first = _off("v", 260, 1260, 150, "v")
        second = _off("w", 260, 1260, 150, "w")
        left, conflict = _propagated(
            c, [(first, "v off", "v"), (second, "w off", "w")], False
        )
        assert conflict is not None
        text = str(ConstraintError.of(conflict))
        for line in (
            "v right of 260..1260: v >= 1.41 um (option 2)",
            "w left of 260..1260: w <= 0.11 um (option 1)",
            "w at most 1 um left of v: w >= v - 1 um",
            "v off: one of its options 1 to 2 holds",
            "w off: one of its options 1 to 2 holds",
        ):
            self.assertIn(line, text)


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
def _crossings_found() -> Iterator[list[str]]:
    """The owners of the shapes that a lowering finds to cross a matched
    band under equal coverage (`keep_off._crossing`), as it finds them."""
    found: list[str] = []
    crossing = keep_off._crossing

    def recorded(*args: Any) -> Any:
        crosses = crossing(*args)
        if crosses is not None:
            found.append(args[1].owner)
        return crosses

    with mock.patch.object(keep_off, "_crossing", recorded):
        yield found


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
        # draw pass on its pinned rows too: no pass finds a crossing.
        with _crossings_found() as found:
            equal = _lowered("gf180mcuD", self.COLUMNS, self.ABSOLUTE, True, "equal")
        self.assertEqual(found, [])
        share = _shares(equal, "m3")
        self.assertEqual((share["M1"], share["M2"]), (0, 0))

    def test_the_room_keeps_off_a_crossing_that_only_pinned_gaps_prove(self) -> None:
        # The constraints that lowering the columns of ABSOLUTE would state
        # on the rows as placed, for the room that they need (`room`), find
        # the crossings in the discovery problem, not on the pinned rows.
        layout, _ = _placed("gf180mcuD")
        graph = replace(self.COLUMNS, same_metals=_EQUAL_OFF)
        with _crossings_found() as found:
            self.assertIsNotNone(lowered.room(layout.snapshot(), graph, self.ABSOLUTE))
        self.assertEqual(found, [])

    def test_a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove(
        self,
    ) -> None:
        # The pair's rows in a frame beside another, the columns of ABSOLUTE
        # with c and d, which windows in the pair's row hold over M1's gates
        # and beyond M2's, so that no place gives the members one share: the
        # lowering fails, and the room that it reports on frames side by
        # side is built again with the orders that it stated (`lower`), here
        # one of b and d, as a picture's states those that it leaves open.
        # The rebuild takes the crossings that the failed lowering found in
        # the discovery problem, c's, and keeps a and b off the gates.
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
        stating = passes._lower_cut_choices
        rebuilt: list[object] = []
        built = passes._built

        def stated(*args: Any, **kwargs: Any) -> Any:
            try:
                return stating(*args, **kwargs)
            except ConstraintError as error:
                error.orders = (left_to_right(["b", "d"]),)
                raise

        def rebuild(*args: Any, **kwargs: Any) -> Any:
            rebuilt.append(built(*args, **kwargs))
            return rebuilt[-1]

        with (
            mock.patch.object(passes, "_lower_cut_choices", stated),
            mock.patch.object(passes, "_built", rebuild),
            _crossings_found() as found,
        ):
            with self.assertRaises(ConstraintError) as raised:
                apply_lowering(layout, graph, {**absolute, **within}, widen=False)
            # The room is a request of its own, built when it is asked for.
            _ = raised.exception.room
        self.assertEqual(len(rebuilt), 1)
        self.assertIsNotNone(rebuilt[0])
        self.assertEqual(set(found), {"c"})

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
        # BranchTest's via v at FIXED_PAD under equal coverage. The room
        # reads the crossings in the decide pass's discovery problem, not at
        # one cut, and finds those that the decide pass finds.
        layout, _ = _placed("gf180mcuD")
        graph = replace(BranchTest.PAD, same_metals=_EQUAL_OFF)
        pins = self.FIXED_PAD
        decided: list[object] = []
        roomed: list[object] = []
        lower, build = assembly.lower, passes._build

        def deciding(*args: Any, **kwargs: Any) -> Any:
            # The decide pass's: every gap free, neither dry nor built only.
            found = kwargs.get("free_gaps") and not (
                kwargs.get("dry") or kwargs.get("build_only")
            )
            try:
                return lower(*args, **kwargs)
            except results.Decided as decision:
                decided.extend([decision.crossings] if found else [])
                raise

        def built(*args: Any, **kwargs: Any) -> Any:
            # The crossings that the room's constraints take.
            roomed.extend([args[-1]] if args[-1] is not None else [])
            return build(*args, **kwargs)

        with (
            mock.patch.object(assembly, "lower", deciding),
            mock.patch.object(passes, "_build", built),
        ):
            self.assertIsNotNone(lowered.room(layout.snapshot(), graph, pins))
            apply_lowering(layout, graph, pins)
        self.assertEqual(len(decided), 1)
        self.assertEqual(roomed, decided)

    def test_a_failed_decide_pass_reports_the_room_by_its_crossings(self) -> None:
        # v at FIXED_PAD, and x's m2 track w, 4 um wide, which an order holds
        # between the pair's row and vss's, whose gap the rows pin at 0: the
        # single-cut pass, every gap free, holds, and the decide pass, the
        # pinned gap held, fails. The room that the error reports reads the
        # single-cut pass's constraints, every via one cut, as designed, but
        # with the crossings that the decide pass found, rather than the
        # single-cut pass's own, which v's pads are among.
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
        decided: list[object] = []
        kept: dict[int, object] = {}
        made: list[results.Made | None] = []
        lower, keep, single = assembly.lower, assembly.kept_off, passes._single_room

        def deciding(*args: Any, **kwargs: Any) -> Any:
            # The decide pass's: every gap free, neither dry nor built only.
            found = kwargs.get("free_gaps") and not (
                kwargs.get("dry") or kwargs.get("build_only")
            )
            try:
                return lower(*args, **kwargs)
            except ConstraintError as error:
                decided.extend([error.crossings] if found else [])
                raise

        def keeping(*args: Any, **kwargs: Any) -> Any:
            # Each set of constraints' crossings, by the constraints.
            gates, ruled_out, crossed = keep(*args, **kwargs)
            kept[id(args[2])] = crossed
            return gates, ruled_out, crossed

        def rebuilt(*args: Any, **kwargs: Any) -> Any:
            # The single-cut pass's constraints, which the room reads.
            made.append(single(*args, **kwargs))
            return made[-1]

        with (
            mock.patch.object(assembly, "lower", deciding),
            mock.patch.object(assembly, "kept_off", keeping),
            mock.patch.object(passes, "_single_room", rebuilt),
        ):
            with self.assertRaises(ConstraintError) as raised:
                apply_lowering(
                    layout,
                    graph,
                    pins,
                    native.objects,
                    native.object_layers,
                    widen=False,
                )
            # The room is a request of its own, built when it is asked for.
            _ = raised.exception.room
        self.assertEqual(decided, [frozenset()])
        (room,) = made
        assert room is not None
        self.assertEqual(kept[id(room[0])], frozenset())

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


class PlacedTest(unittest.TestCase):
    """The shapes that equal coverage places, and how, on M1's and M2's
    gates as on gf180mcuD (EqualTest), where nothing moves; M1's first
    gate covered over 0.12 or 0.28 um of its 1 um, by what stands there
    before the routing."""

    GATES = (
        ("M1", Rect(-2780, 4040, -1780, 5040)),
        ("M1", Rect(-1260, 4040, -260, 5040)),
        ("M2", Rect(260, 4040, 1260, 5040)),
        ("M2", Rect(1780, 4040, 2780, 5040)),
    )

    def _gates(self) -> list[Gate]:
        return [Gate("s", "equal", m, rect, _at(rect)) for m, rect in self.GATES]

    def _solved(
        self, f: Footprint, variable: str, low: int, high: int, over: int, equal: bool
    ) -> int:
        """Where ``variable``, ``f``'s, from ``low`` to ``high`` nm and
        pulled low, stands, with M1's first gate covered over ``over`` nm
        on m3 before the routing, and the shares equal if ``equal``."""
        c = Constraints(5)
        _between(c, variable, low, high)
        c.objective[variable] = 1
        c.ties = [variable]
        gates = self._gates()
        if equal:
            crossing = _crossing(c, f, gates)
            assert crossing is not None
            fixed = [Shape("m3", Rect(-1780 - over, 4040, -1700, 5040), "x")]
            _covered_equally(c, 0, "s", ("M1", "M2"), gates, [crossing], fixed, 100_000)
        return c.settle(c.solve())[variable]

    def test_a_column_that_ends_in_a_band_covers_the_gates_over_what_it_crosses(
        self,
    ) -> None:
        # A column from y = 4.5 um, within the gates, up past them covers
        # each over 0.54 um of its 1 um, wherever it stands along x.
        column = Footprint(
            "rise",
            "m3",
            "x",
            Expr("c", -140),
            Expr("$zero", 4500),
            Expr("c", 140),
            Expr("$zero", 7000),
        )
        c = Constraints(5)
        _between(c, "c", 0, 3000)
        crossing = _crossing(c, column, self._gates())
        assert crossing is not None
        _, _, axis, spans = crossing
        self.assertEqual(axis, "x")
        self.assertEqual(spans, [(m, rect.x0, rect.x1, 540) for m, rect in self.GATES])
        # M1's 0.12 um over 1 um of its gate area, 6 %: the column stands
        # over as much of M2's first gate, within 1 % of its area, from
        # 0.19 um of it, at x = 0.31 um; without the shares, at 0.
        self.assertEqual(self._solved(column, "c", 0, 3000, 120, False), 0)
        self.assertEqual(self._solved(column, "c", 0, 3000, 120, True), 310)

    def test_a_track_along_the_gates_stands_where_its_height_matches_the_shares(
        self,
    ) -> None:
        # A track along M2's gates, not M1's, 0.28 um high: M1's 14 % asks
        # for 0.13 to 0.15 um of the gates' 1 um height under it, which,
        # pulled low, it gives from below them, at y = 3.89 um; without
        # the shares, as low as it can, at 3 um.
        track = Footprint(
            "track",
            "m3",
            "x",
            Expr("$zero", -200),
            Expr("t", 0),
            Expr("$zero", 3000),
            Expr("t", 280),
        )
        c = Constraints(5)
        _between(c, "t", 3000, 6000)
        crossing = _crossing(c, track, self._gates())
        assert crossing is not None
        self.assertEqual(crossing[2], "y")
        self.assertEqual(self._solved(track, "t", 3000, 6000, 280, False), 3000)
        self.assertEqual(self._solved(track, "t", 3000, 6000, 280, True), 3890)


def _at(channel: Rect) -> Footprint:
    """``channel`` as a gate's footprint where nothing moves."""
    return Footprint(
        "gate",
        "diff",
        "",
        Expr("$zero", channel.x0),
        Expr("$zero", channel.y0),
        Expr("$zero", channel.x1),
        Expr("$zero", channel.y1),
    )


class FilledTest(unittest.TestCase):
    def test_a_fill_drawn_over_a_gate_after_the_solve_is_refused(self) -> None:
        # What the lowering draws at the chosen coordinates, after its
        # solve, a notch's fill among it: on a conductor over a gate, it is
        # refused; a cut, or metal beside the gate, isn't.
        channel = Rect(260, 4040, 1260, 5040)
        at = Footprint(
            "M2's gate",
            "diff",
            "",
            Expr("$zero", channel.x0),
            Expr("$zero", channel.y0),
            Expr("$zero", channel.x1),
            Expr("$zero", channel.y1),
        )
        gates = [Gate("off", "none", "M2", channel, at)]
        check_kept_off(gates, [("$pad_join:a", Shape("via1", channel, "x"))], ())
        check_kept_off(
            gates,
            [("$pad_join:a", Shape("m2", Rect(1260, 4500, 1500, 4600), "x"))],
            (),
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"off: \$pad_join:a \(m2, x\) at .* stands over M2's gate at .*: the "
            "lowering draws it after the solve",
        ):
            check_kept_off(
                gates,
                [("$pad_join:a", Shape("m2", Rect(1000, 4500, 1400, 4600), "x"))],
                (),
            )

    def test_shares_that_overlapping_shapes_leave_apart_are_refused(self) -> None:
        # The solve counts each shape's area over a gate alone; the check
        # after it measures their union: two m2 shapes over the same half
        # of M1's gate are half its area, not all of it, against all of
        # M2's under one.
        gates = [
            Gate("equal", "equal", member, channel, _at(channel))
            for member, channel in (
                ("M1", Rect(0, 0, 1000, 1000)),
                ("M2", Rect(2000, 0, 3000, 1000)),
            )
        ]
        half = Shape("m2", Rect(0, 0, 500, 1000), "x")
        whole = Shape("m2", Rect(2000, 0, 3000, 1000), "x")
        check_kept_off(
            gates, [("a", whole)], [Shape("m2", Rect(0, 0, 1000, 1000), "x")]
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"m2 over 100 % of M2's, 50 % of M1's gate area, 50 % apart, past 1 %, "
            "as drawn, though the solve placed the routing that crosses the gates",
        ):
            check_kept_off(gates, [("a", half), ("b", half), ("c", whole)], ())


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
