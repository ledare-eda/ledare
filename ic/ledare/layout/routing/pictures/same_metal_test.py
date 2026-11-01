"""A picture's statement of the same metal over a matched group's gates,
`same_metal(*members, coverage="none")`: refused as written where it can't
mean anything, and by the layout where its members aren't a group that
asks for the same metal; checked by expand against the picture, which
shows no gate; held by the lowering, which keeps its metal off the
members' gates, choosing a place for a column that crosses them, or names
the conflict where none holds; and checked by finish against the drawn
cell, as the matching test then measures it."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.ledare import units
from ic.ledare.layout import layout as layout_lib
from ic.ledare.layout import matching, techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering import (
    Expr,
    Footprint,
    _check_kept_off,
    _Gate,
    _propagated,
    _ruled_out,
    lower,
)
from ic.ledare.layout.routing.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    PictureError,
    Stated,
    draw,
    expand,
    parse,
    same_metal,
)
from ic.ledare.layout.routing.pictures.expansion import Expansion
from ic.ledare.layout.signoff.tap_distance_testing import fixture_pdk
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import minimal_match, moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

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


def _placed(pdk_name: str, *, matched: bool = True) -> tuple[Layout, NativeRows]:
    pdk = fixture_pdk(pdk_name)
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


class DeclarationTest(unittest.TestCase):
    def test_a_declaration_names_what_it_states(self) -> None:
        self.assertEqual(
            str(same_metal("M1", "M2", coverage="none")),
            'same_metal("M1", "M2", coverage="none")',
        )

    def test_a_declaration_that_means_nothing_is_refused(self) -> None:
        for members, coverage, message in (
            (("M1",), "none", "at least two devices"),
            (("M1", "M1"), "none", "at least two devices"),
            (("M1", "M2", "M1"), "none", "names M1 twice"),
            (("M1", ""), "none", "name each member"),
            (("M1", "M2"), "equal", "coverage='equal': say \"none\""),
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
        self.assertEqual(techniques.COVERING, matching.METALS)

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
    pdk_name: str, graph: core.Graph, pins: dict[str, Shape], stated: bool
) -> Layout:
    """``graph``, with the same metal over M1 and M2 kept off if
    ``stated``, lowered on the rows of ``_placed``, at ``pins``."""
    layout, _ = _placed(pdk_name)
    off = (core.SameMetal("off", ("M1", "M2"), "none"),) if stated else ()
    lower(layout, replace(graph, same_metals=off), pins)
    return layout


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
        gates = [_Gate("off", "M2", channel, at)]
        _check_kept_off(gates, [("$pad_join:a", Shape("via1", channel, "x"))])
        _check_kept_off(
            gates, [("$pad_join:a", Shape("m2", Rect(1260, 4500, 1500, 4600), "x"))]
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"off: \$pad_join:a \(m2, x\) at .* stands over M2's gate at .*: the "
            "lowering draws it after the solve",
        ):
            _check_kept_off(
                gates, [("$pad_join:a", Shape("m2", Rect(1000, 4500, 1400, 4600), "x"))]
            )


class FinishTest(unittest.TestCase):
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
