"""The statements of techniques as `Layout`'s constructors make them and
`Layout.state` and `finish` hold them, whoever drew the cell: shield,
clear, spacing, the same metal, the waiver of unrelated conductors and a
width, whose check of the cell's wires (`techniques.narrow_wires`) is
held on shapes of the test's own, and gaps held equal (`alike`). Their
texts, their normal forms and the constructors' refusals, each a
LayoutError; what `Layout.state` refuses of the layout's schematic and rows,
and that it states none of several if one can't hold; and `finish`'s checks
of the drawn cell against them, on cells routed from graphs kept as text
(graph_texts.py) and on a placed block's metal; and the distance that the
lowering keeps of a spacing that the graph holds. The cells' graphs are the
pictures' that the pictures' statements_test and unrelated_conductors_test
drew, kept as text (testdata/shielded.txtpb, shielded_strapped.txtpb and
unrelated_fixed.txtpb, each naming the program that wrote it), so that
these tests outlive the pictures (stick_blocks.md, 7e). The rows that the
graphs route are stick diagrams of rows alone (testdata/stated_*.stk),
placed as the drawing step places them (`case_drawing.rows`)."""

from __future__ import annotations

import re
import sys
import unittest
from collections.abc import Callable, Collection, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any, cast
from unittest import mock

from ledare import units, units_pb2
from ledare.layout import cell as cells
from ledare.layout import child_cells, techniques
from ledare.layout import layout as layout_lib
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    allow_unrelated_conductors,
    clear,
    same_metal,
    shield,
    spacing,
    width,
)
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Spacing
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import (
    Intent,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    no_connect,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")
_TESTDATA = Path(__file__).parent / "testdata"

# The pair, M1, below a tap of vss and above the other row, M2: ina's gate
# rises on its column A between vss's columns S and T, which land on the
# top tap's rail; V, vss's pin, takes them down to both rows' sources. The
# file's comment sketches it.
SHIELDED = _TESTDATA / "shielded.txtpb"

# SHIELDED's rows, but S and T joined above A, landed on no rail, and the
# pair's sources strapped up to the top tap's rail: the shield reaches the
# rail through the sources' collector and its contacts.
STRAPPED = _TESTDATA / "shielded_strapped.txtpb"

# The matched pair M1 M2 above a tap and M3 below it: x's column T rises
# from M3's drain where it stands, over a gate of the pair, on gf180mcuD.
FIXED = _TESTDATA / "unrelated_fixed.txtpb"

WHY = "the column of x stands where its contact does"


def _block(pdk: pdks.Pdk, *, vdd: bool = False) -> Block:
    """M1, the pair, and M2, the other row, whose gate is port y; with
    `vdd`, M2's source on a supply, for a second net that may shield."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", nmos, d="out", g="ina", s="vss", b="vss")
    netlist.add(
        "M2", nmos, d=no_connect("x"), g="y", s="vdd" if vdd else "vss", b="vss"
    )
    ports = [inp("ina"), inp("y"), out("out"), ground("vss")]
    return netlist.build("stated", ports + ([supply("vdd")] if vdd else []))


def _placed(
    pdk_name: str, *, vdd: bool = False, single: Sequence[str] = ()
) -> tuple[Layout, NativeRows]:
    """`_block`'s rows: the top tap, the pair and the other row. Its rows
    are 7.79 um from their tap on sky130A, which draws them at Magic's 15
    um (decisions/rows.md, "A fixture of Ledare's whose subject isn't the
    tap distance ..."). The nets of `single` keep single cuts."""
    pdk = fixture_pdk(pdk_name)
    layout = Layout(_block(pdk, vdd=vdd), pdk)
    if single:
        layout.state(
            layout_lib.single_cuts(
                single, why="the test's subject is the routing, not the cuts"
            )
        )
    native = case_drawing.rows(layout, "stated_rows.stk")
    # No graph routes y: its pin is the strap of M2's gates, written into
    # the cell.
    (strap,) = (
        s
        for s in layout.cell.shapes
        if s.net == "y" and s.layer == layout.tech.conductors[0]
    )
    layout.cell.pin("y", strap.layer, strap.rect)
    return layout, native


def _lowered(
    layout: Layout, native: NativeRows, path: Path, *spacings: Spacing
) -> DrawnGraph:
    """The graph at `path`, with `spacings` the lowering keeps, lowered on
    `native` and applied to `layout`, as a diagram's drawing lowers its
    expansion's graph with the spacings that it states."""
    graph = replace(graph_texts.read(path), spacings=spacings)
    return apply_lowering(layout, graph, native.pins, objects_of(native))


def _drawn(pdk_name: str) -> tuple[Layout, NativeRows]:
    """SHIELDED on `_placed`'s rows, ina shielded by vss and the pair kept
    clear."""
    layout, native = _placed(pdk_name)
    layout.state(shield("ina", by="vss"), clear("pair"))
    _lowered(layout, native, SHIELDED)
    return layout, native


def _spaced(times: int) -> Spacing:
    """The routing IR's spacing of ina from vss, named and labelled as the
    statement that it holds, as a diagram's expansion names it."""
    stated = f'spacing("ina", "vss", times={times})'
    return Spacing(stated, ("ina",), ("vss",), times, label=stated)


SPACED = _spaced(2)


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdks.Pdk) -> str:
    """An inverter, a block to place over the pair."""
    w = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * w}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
    """


def _parent(pdk: pdks.Pdk) -> Block:
    """The pair, M1, and an inverter, X1, driving z, which nothing else is
    on."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", nmos, d="out", g="ina", s="vss", b="vss")
    netlist.add(
        "X1",
        inverter(units.um(1), pdk),
        a="ina",
        y=no_connect("z"),
        vdd="vdd",
        vss="vss",
    )
    ports = [inp("ina"), out("out"), supply("vdd"), ground("vss")]
    return netlist.build("stated_parent", ports)


def _with_inverter(pdk_name: str) -> tuple[Layout, NativeRows]:
    """`_parent`'s layout, the pair above a tap, the inverter's cell drawn
    as its child's."""
    pdk = pdks.load(pdk_name)
    block = _parent(pdk)
    # The inverter drawn from its stick diagram (testdata/inverter.stk).
    drawer = case_drawing.layout(inverter, "inverter.stk")
    layout = Layout(block, pdk, child_cells.drawn(block, pdk, [drawer]))
    native = case_drawing.rows(layout, "stated_pair.stk")
    return layout, native


def _matched_block(
    pdk: pdks.Pdk, match: Callable[[tuple[str, ...]], Sequence[Intent]], name: str
) -> Block:
    """M1 and M2, diodes of two fingers each, a group matched by `match`,
    and M3, a diode of one finger, whose net, x, is no terminal of
    either."""
    core = pdk.device_class("core")
    pair = core.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    netlist.add(
        "M3", core.nmos(w=units.um(2), l=units.um(1)), d="x", g="x", s="vss", b="vss"
    )
    netlist.add_intents(*match(("M1", "M2")))
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
    return netlist.build(name, ports)


def _matched(
    match: Callable[[tuple[str, ...]], Sequence[Intent]], name: str
) -> tuple[Layout, NativeRows]:
    """`_matched_block`'s rows on gf180mcuD: the pair, a tap of vss, and M3
    below it."""
    pdk = fixture_pdk("gf180mcuD")
    layout = Layout(_matched_block(pdk, match, name), pdk)
    native = case_drawing.rows(layout, "stated_matched.stk")
    return layout, native


class ConstructorsTest(unittest.TestCase):
    """`Layout`'s constructors of statements: the text that names what each
    states, its normal form, and its refusals, each a LayoutError."""

    def test_a_shield_and_a_clear_name_what_they_state(self) -> None:
        self.assertEqual(str(shield("clk", by="vss")), 'shield("clk", by="vss")')
        self.assertEqual(str(clear("pair")), 'clear("pair")')
        self.assertEqual(str(clear("latch", "pair")), 'clear("latch", "pair")')

    def test_a_shield_or_a_clear_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: shield("vss", by="vss"), "a net can't shield itself"),
            (lambda: shield("", by="vss"), r'shield\("", by="vss"\): name the net to'),
            (lambda: shield("clk", by=" "), "name the net that shields it"),
            (lambda: clear(), r"clear\(\): name the rows to keep clear"),
            (lambda: clear("pair", ""), "'' names no row"),
            (lambda: clear("pair", "pair"), "names pair twice"),
        ):
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                make()

    def test_a_spacing_reads_one_way_whichever_set_comes_first(self) -> None:
        stated = spacing(("outp", "outn"), "clk", times=2)
        self.assertEqual(str(stated), 'spacing("clk", ("outn", "outp"), times=2)')
        self.assertEqual(stated, spacing("clk", ["outn", "outp", "outn"], times=2))
        self.assertNotEqual(stated, spacing("clk", ("outn", "outp"), times=3))

    def test_a_spacing_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: spacing("clk", (), times=2), "name a net, or nets, on each side"),
            (lambda: spacing("", "out", times=2), "name a net, or nets, on each side"),
            (lambda: spacing("clk", ("clk", "out"), times=2), "clk is on both sides"),
            (lambda: spacing("clk", "out", times=1), "times=1: a whole number"),
            (lambda: spacing("clk", "out", times=0), "times=0: a whole number"),
            # Factors that aren't whole numbers are deferred.
            (
                lambda: spacing("clk", "out", times=cast(int, 2.5)),
                "times=2.5: a whole number",
            ),
            (lambda: spacing("clk", "out", times=True), "times=True: a whole number"),
        ):
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                make()

    def test_an_opt_out_of_g13_says_why(self) -> None:
        with self.assertRaisesRegex(LayoutError, "why"):
            layout_lib.no_end_pads("clk", why="")

    def test_a_same_metal_names_what_it_states(self) -> None:
        for coverage in techniques.COVERAGES:
            self.assertEqual(
                str(same_metal("M1", "M2", coverage=coverage)),
                f'same_metal("M1", "M2", coverage="{coverage}")',
            )

    def test_a_same_metal_that_means_nothing_is_refused(self) -> None:
        for members, coverage, message in (
            ((), "none", "at least one device"),
            (("M1", "M1"), "none", "names M1 twice"),
            (("M1", "M2", "M1"), "none", "names M1 twice"),
            (("M1", ""), "none", "name each member"),
            (("M1", "M2"), "some", "coverage='some': say \"none\""),
        ):
            with self.subTest(members=members, coverage=coverage):
                with self.assertRaisesRegex(LayoutError, message):
                    same_metal(*members, coverage=coverage)

    def test_a_waiver_names_what_it_states(self) -> None:
        self.assertEqual(
            str(allow_unrelated_conductors("M2", "M1", why=WHY)),
            f"allow_unrelated_conductors('M1', 'M2', why={WHY!r})",
        )

    def test_a_waiver_that_means_nothing_is_refused(self) -> None:
        for members, why, message in (
            (("M1",), WHY, "by all its members"),
            (("M1", "M2", "M1"), WHY, "names M1 twice"),
            (("M1", ""), WHY, "name valid devices"),
            (("M1", "M2"), " ", "say why"),
        ):
            with self.subTest(members=members, why=why):
                with self.assertRaisesRegex(LayoutError, message):
                    allow_unrelated_conductors(*members, why=why)


class StateTest(unittest.TestCase):
    """What `Layout.state` refuses of the layout's schematic and rows, and
    when."""

    def test_the_layout_refuses_what_it_cant_hold(self) -> None:
        layout, _ = _placed("gf180mcuD", vdd=True)
        for stated, message in (
            (
                techniques.Shielded("ina", "out"),
                'shield("ina", by="out"): out is not a supply or ground port',
            ),
            (
                techniques.Cleared(("load",)),
                'clear("load"): no row named load; the rows are top, pair, other',
            ),
            (
                techniques.Cleared(("top", "other")),
                'clear("top", "other"): its rows aren\'t next to each other, as '
                "pair is between them; name every row from the first to the last",
            ),
            (
                techniques.Cleared(("top",)),
                'clear("top"): its rows hold no transistors, whose diffusion it '
                "keeps clear",
            ),
            (techniques.Shielded("vss", "vss"), "a net can't shield itself"),
        ):
            with (
                self.subTest(str(stated)),
                self.assertRaisesRegex(LayoutError, re.escape(message)),
            ):
                layout.state(stated)

    def test_a_net_is_shielded_by_one_net(self) -> None:
        layout, _ = _placed("gf180mcuD", vdd=True)
        layout.state(shield("ina", by="vss"))
        layout.state(shield("ina", by="vss"))
        message = 'shield("ina", by="vdd"): ina is already shielded by vss'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(shield("ina", by="vdd"))
        message = 'shield("out", by="vdd"): out is already shielded by vss'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(shield("out", by="vss"), shield("out", by="vdd"))

    def test_a_spacing_names_the_schematics_nets(self) -> None:
        layout, _ = _placed("gf180mcuD")
        message = 'spacing("clk", "ina", times=2): clk is not a net of stated'
        with self.assertRaisesRegex(LayoutError, re.escape(message)):
            layout.state(spacing("ina", "clk", times=2))

    def test_a_net_isnt_spaced_from_its_own_shield(self) -> None:
        # In either order, and in one call; another net may be spaced from
        # the shield.
        message = (
            'spacing("ina", "vss", times=2): vss shields ina (shield("ina", '
            'by="vss")) within room for another wire of it, which a spacing of '
            "the two contradicts once it asks for that room (from 3 times the "
            "least spacing, where a layer's wires are as wide as its spacing) and "
            "short of it narrows: state one or the other"
        )
        for first, second in (
            ((shield("ina", by="vss"),), (spacing("ina", "vss", times=2),)),
            ((spacing("ina", "vss", times=2),), (shield("ina", by="vss"),)),
            ((), (shield("ina", by="vss"), spacing(("ina", "out"), "vss", times=2))),
        ):
            with self.subTest(first=first, second=second):
                layout, _ = _placed("gf180mcuD")
                layout.state(*first)
                expected = (
                    message.replace(
                        'spacing("ina", "vss"', 'spacing(("ina", "out"), "vss"'
                    )
                    if not first
                    else message
                )
                with self.assertRaisesRegex(LayoutError, re.escape(expected)):
                    layout.state(*second)
        layout, _ = _placed("gf180mcuD")
        layout.state(shield("ina", by="vss"), spacing("out", "vss", times=2))
        # A shielded net that sorts after its shield, x after vdd.
        layout, _ = _placed("gf180mcuD", vdd=True)
        layout.state(shield("x", by="vdd"))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing("vdd", "x", times=2): vdd shields x ('),
        ):
            layout.state(spacing("x", "vdd", times=2))
        # The routing IR's spacing, which the lowering keeps, too.
        layout, native = _placed("gf180mcuD")
        layout.state(shield("ina", by="vss"))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('spacing apart: spacing("ina", "vss", times=2): vss shields ina'),
        ):
            _lowered(layout, native, SHIELDED, Spacing("apart", ("ina",), ("vss",), 2))

    def test_it_states_none_of_them_if_one_cant_hold(self) -> None:
        layout, native = _placed("gf180mcuD")
        with self.assertRaisesRegex(LayoutError, "no row named load"):
            layout.state(clear("pair"), clear("load"))
        # So finish doesn't check the pair kept clear.
        _lowered(layout, native, SHIELDED)
        layout.cell.add("m4", native.rows[1].active, "y")
        with self.assertRaises(LayoutError) as caught:
            layout.finish()
        self.assertNotIn("clear(", str(caught.exception))

    def test_only_on_native_rows_before_finish(self) -> None:
        pdk = pdks.load("gf180mcuD")
        message = "state techniques after place_rows"
        with self.assertRaisesRegex(LayoutError, message):
            Layout(_block(pdk), pdk).state(clear("pair"))
        layout, native = _placed("gf180mcuD")
        _lowered(layout, native, SHIELDED)
        layout.finish()
        with self.assertRaisesRegex(LayoutError, "is finished and can't change"):
            layout.state(clear("pair"))

    def test_the_layout_refuses_same_metal_members_that_arent_a_group_asking_for_it(
        self,
    ) -> None:
        for match, name, members, message in (
            (moderate_match, "kept", ("M1", "M9"), "M9 is not a MOSFET of kept_"),
            (
                moderate_match,
                "kept",
                ("M1", "M3"),
                "M1 and M3 aren't a matched group of kept_",
            ),
            (minimal_match, "unkept", ("M1", "M2"), "doesn't ask for the same metal"),
        ):
            with self.subTest(members=members, name=name):
                layout, _ = _matched(match, name)
                with self.assertRaisesRegex(LayoutError, message):
                    layout.state(same_metal(*members, coverage="none"))

    def test_the_layout_refuses_a_waivers_members_that_arent_one_such_group(
        self,
    ) -> None:
        for match, name, members in (
            (precise_match, "unrelated", ("M1", "M3")),
            (precise_match, "unrelated", ("M1", "M2", "M3")),
            (moderate_match, "related", ("M1", "M2")),
        ):
            with self.subTest(name=name, members=members):
                layout, _ = _matched(match, name)
                with self.assertRaisesRegex(
                    LayoutError, "aren't all the members of one matched group"
                ):
                    layout.state(allow_unrelated_conductors(*members, why=WHY))

    def test_the_cell_records_a_waiver(self) -> None:
        # In the cell's library, which the matching test reads.
        layout, native = _matched(precise_match, "unrelated")
        layout.state(allow_unrelated_conductors("M1", "M2", why=WHY))
        _lowered(layout, native, FIXED)
        cell = layout.finish()
        (allowed,) = cell.allow_unrelated_conductors
        self.assertEqual((allowed.members, allowed.why), (("M1", "M2"), WHY))
        back = cells.from_library(cell.library("gf180mcuD"))
        self.assertEqual(
            back.allow_unrelated_conductors, cell.allow_unrelated_conductors
        )


class AlikeTest(unittest.TestCase):
    """Gaps held equal (`Layout`'s `alike`), as a diagram's symmetry
    statements state the gaps that they keep each other's images: each gap
    named by two adjacent rows, the row above it and the row below, two
    gaps or more, each once, for a reason."""

    def test_gaps_held_equal_are_two_adjacent_rows_each(self) -> None:
        layout, _ = _placed("gf180mcuD")
        why = "the test's subject"
        for gaps, refused in (
            (
                (("top", "pair"), ("top", "other")),
                "top and other aren't two adjacent rows",
            ),
            (
                (("top", "pair"), ("other", "pair")),
                "other and pair aren't two adjacent rows",
            ),
            ((("top", "pair"), ("pair", "e")), "pair and e aren't two adjacent rows"),
        ):
            with self.subTest(gaps=gaps):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    layout.state(layout_lib.alike(*gaps, why=why))
        for gaps, said, refused in (
            ((("top", "pair"),), why, "name two gaps or more"),
            ((("top", "pair"), ("top", "pair")), why, "names top to pair twice"),
            ((("top", "pair"), ("pair", "other")), " ", "say why"),
        ):
            with self.subTest(gaps=gaps, why=said):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    layout_lib.alike(*gaps, why=said)
        layout.state(layout_lib.alike(("top", "pair"), ("pair", "other"), why=why))


class LoweringTest(unittest.TestCase):
    """What the lowering keeps of a spacing that a graph holds."""

    def test_the_lowering_keeps_the_distance_where_the_nets_face(self) -> None:
        # Without the spacing, A stands a spacing from S and T; with it,
        # twice that, on m2 and m3 alike, in a cell as large. ina and vss
        # keep single cuts, as the subject is the distance, not the cuts:
        # their second cuts take room that the spacing moves the columns
        # into, so that with them the spacing widens the cell, and on
        # sky130A keeps some of their vias at one cut.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                found = {}
                for spaced in (False, True):
                    layout, native = _placed(pdk_name, single=("ina", "vss"))
                    if spaced:
                        layout.state(spacing("ina", "vss", times=2))
                    _lowered(layout, native, SHIELDED, *([SPACED] if spaced else []))
                    layout.finish()
                    shapes = list(layout.cell.shapes)
                    found[spaced] = (
                        {m: _least_gap(shapes, "ina", "vss", m) for m in ("m2", "m3")},
                        layout.cell.bbox,
                    )
                tech = layout.tech
                (plain, box), (wide, wide_box) = found[False], found[True]
                self.assertEqual(box, wide_box)
                for m in ("m2", "m3"):
                    self.assertLess(plain[m], 2 * tech.space(m), plain)
                    self.assertGreaterEqual(wide[m], 2 * tech.space(m), wide)

    def test_a_distance_that_cant_fit_names_the_spacing_in_the_conflict(
        self,
    ) -> None:
        layout, native = _placed("gf180mcuD")
        layout.state(spacing("ina", "vss", times=20))
        with self.assertRaises(ConstraintError) as caught:
            _lowered(layout, native, SHIELDED, _spaced(20))
        # A spacing keeps a room of an end pad as it keeps a pad, its words
        # naming the room (decisions/routing.md, "The lowering keeps the
        # room of the end pad ...").
        self.assertRegex(
            str(caught.exception),
            r"\n  order\.\S+: \S+ (below|left of) \S+ on m[23](, keeping the room "
            r"of .+? would release)?, 5\.6 um apart on m[23] by "
            r"spacing\(\"ina\", \"vss\", times=20\): ",
        )


class FinishTest(unittest.TestCase):
    """The statements hold whoever drew the cell: `finish` checks the drawn
    cell against them."""

    def test_the_drawn_cell_holds_what_is_stated(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = _drawn(pdk_name)
                layout.finish()

    def test_a_shield_lands_through_contacts_strapped_to_a_rail(self) -> None:
        # Through the collector's contacts, which the pair straps to the top
        # tap's rail.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = _placed(pdk_name)
                layout.state(shield("ina", by="vss"))
                _lowered(layout, native, STRAPPED)
                layout.finish()

    def test_metal_of_another_net_between_a_column_and_its_shield(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = _drawn(pdk_name)
                victim = _column(layout.cell.shapes, "ina")
                right = _beside(layout.cell.shapes, victim, "vss")
                grid = layout.tech.grid
                between = Rect(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1)
                layout.cell.add("m3", between, "out")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        'shield("ina", by="vss"): ina\'s m3 column at x = '
                        f"{victim.cx / 1000:g} um has out's m3 nearest on its right, "
                        f"at x = {between.cx / 1000:g} um, from y = "
                    ),
                ):
                    layout.finish()

    def test_another_nets_column_on_a_neighbouring_layer(self) -> None:
        # Over the column, or between it and its shield, on m4.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = _drawn(pdk_name)
                shapes, grid = list(layout.cell.shapes), layout.tech.grid
                victim = _column(shapes, "ina")
                right = _beside(shapes, victim, "vss")
                column = f'shield("ina", by="vss"): ina\'s m3 column at x = {victim.cx / 1000:g} um'
                stated = [techniques.Shielded("ina", "vss")]
                over = [*shapes, Shape("m4", victim, "out")]
                self.assertEqual(
                    techniques.unshielded_columns(
                        layout.tech, over, layout.cell.pins, stated
                    ),
                    [
                        f"{column} has out's m4 column over it from y = "
                        f"{victim.y0 / 1000:g} to {victim.y1 / 1000:g} um"
                    ],
                )
                gap = Rect(victim.x1 + grid, victim.y0, right.x0 - grid, victim.y1)
                layout.cell.add("m4", gap, "x")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(
                        f"{column} has x's m4 column between it and vss's m3 on its "
                        "right, from y = "
                    ),
                ):
                    layout.finish()

    def test_a_shield_missing_far_or_cut_off_from_its_rail_and_pin(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, _ = _drawn(pdk_name)
                tech, shapes, pins = (
                    layout.tech,
                    list(layout.cell.shapes),
                    layout.cell.pins,
                )
                stated = [techniques.Shielded("ina", "vss")]
                self.assertEqual(
                    techniques.unshielded_columns(tech, shapes, pins, stated), []
                )
                # Without the shield's column on the right, T.
                victim = _column(shapes, "ina")
                right = _beside(shapes, victim, "vss")
                t = right.x0 + right.x1

                def of_t(s: Shape) -> bool:
                    return (
                        s.layer == "m3"
                        and s.net == "vss"
                        and s.rect.x0 + s.rect.x1 == t
                    )

                missing = [s for s in shapes if not of_t(s)]
                found = techniques.unshielded_columns(tech, missing, pins, stated)
                self.assertTrue(
                    any("has no m3 on its right" in problem for problem in found),
                    found,
                )
                # On gf180mcuD, the pad on m3 of V's via to the line that
                # joins it to S and T, its two cuts one above the other,
                # reaches into A's span, further right than a shield stands.
                for problem in found:
                    self.assertRegex(
                        problem,
                        r"^shield\(\"ina\", by=\"vss\"\): ina's m3 column at x = \S+ "
                        r"um has (no m3 on its right from y = \S+ to \S+ um, where "
                        r"vss's should be|vss's m3 on its right, at x = \S+ um, from "
                        r"y = \S+ to \S+ um, \S+ um from it, where another m3 wire "
                        r"fits between \(from \S+ um\))$",
                    )
                # T moved right by room for another wire, landed by a pin.
                room = tech.width("m3") + 2 * tech.space("m3")
                moved = [
                    Shape(
                        s.layer,
                        Rect(s.rect.x0 + room, s.rect.y0, s.rect.x1 + room, s.rect.y1),
                        s.net,
                    )
                    if of_t(s)
                    else s
                    for s in shapes
                ]
                far = Rect.bounding(
                    s.rect for s, was in zip(moved, shapes, strict=True) if of_t(was)
                )
                found = techniques.unshielded_columns(
                    tech, moved, [*pins, Pin("vss", "m3", far)], stated
                )
                self.assertTrue(found, found)
                for problem in found:
                    self.assertRegex(
                        problem,
                        r"has vss's m3 on its right, at x = \S+ um, from y = \S+ to "
                        r"\S+ um, \S+ um from it, where another m3 wire fits between "
                        rf"\(from {room / 1000:g} um\)$",
                    )
                # Without the vias that land the shields on the top tap's
                # rail, the shields are vss's through the rows' sources, which
                # aren't strapped to a rail, and V, vss's pin, alone.
                tap_rect = next(s.rect for s in shapes if s.layer == "tap")
                unlanded = [
                    s
                    for s in shapes
                    if not (tech.is_cut(s.layer) and s.rect.overlaps(tap_rect))
                ]
                self.assertEqual(
                    techniques.unshielded_columns(tech, unlanded, pins, stated), []
                )
                found = techniques.unshielded_columns(tech, unlanded, (), stated)
                self.assertEqual(len(found), 2, found)
                for problem, side in zip(found, ("left", "right"), strict=True):
                    self.assertRegex(
                        problem,
                        f"has vss's m3 on its {side}, .* which joins neither vss's "
                        "tap rail nor its pin through metal$",
                    )

    def test_metal_nearer_than_a_spacing_asks(self) -> None:
        # A vss strip just right of A's column, a spacing from it, where the
        # spacing asks for twice that.
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = _placed(pdk_name)
                layout.state(spacing("ina", "vss", times=2))
                _lowered(layout, native, SHIELDED, SPACED)
                tech = layout.tech
                victim = _column(layout.cell.shapes, "ina")
                space = tech.space("m3")
                near = Rect(
                    victim.x1 + space,
                    victim.y0,
                    victim.x1 + space + tech.width("m3"),
                    victim.y0 + tech.width("m3"),
                )
                layout.cell.add("m3", near, "vss")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape('spacing("ina", "vss", times=2): ina\'s m3 at ')
                    + r"\(\S+, \S+\)-\(\S+, \S+\) um and vss's at "
                    + re.escape(
                        f"({near.x0 / 1000:g}, {near.y0 / 1000:g})-({near.x1 / 1000:g}, "
                        f"{near.y1 / 1000:g}) um are {space / 1000:g} um apart, less "
                        f"than {2 * space / 1000:g} um, 2 times m3's least spacing"
                    ),
                ):
                    layout.finish()

    def test_a_spacing_of_nets_without_metal_from_m2_up_is_named(self) -> None:
        layout, _ = _placed("gf180mcuD")
        tech = layout.tech
        shapes = [
            Shape("m1", Rect(0, 0, 1000, 280), "a"),
            Shape("m3", Rect(0, 0, 280, 1000), "b"),
        ]
        self.assertEqual(
            techniques.unspaced_nets(tech, shapes, [techniques.spaced("a", "b", 2)]),
            [
                'spacing("a", "b", times=2): a has no metal on m2, m3, m4, m5 to '
                "keep apart"
            ],
        )
        # Nor are two sets that are never on one layer, a on m2 and b on m3.
        shapes[0] = Shape("m2", Rect(0, 0, 1000, 280), "a")
        self.assertEqual(
            techniques.unspaced_nets(tech, shapes, [techniques.spaced("a", "b", 2)]),
            [
                'spacing("a", "b", times=2): a and b have metal on no layer alike '
                "(m2, against m3), so it keeps nothing apart"
            ],
        )

    def test_metal_of_a_placed_block_nearer_than_a_spacing_asks(self) -> None:
        # The inverter's vdd and y, which the parent names z, nearer than 20
        # times the spacing within the inverter's cell.
        layout, _ = _with_inverter("gf180mcuD")
        layout.state(spacing("vdd", "z", times=20))
        layout.cell.place(
            "X1",
            layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk),
        )
        with self.assertRaisesRegex(
            LayoutError,
            r'spacing\("vdd", "z", times=20\): (vdd|z)\'s m\d at \(.*?\)-\(.*?\) um '
            r"and (vdd|z)'s at \(.*?\)-\(.*?\) um are \S+ um apart, less than \S+ "
            "um, 20 times",
        ):
            layout.finish()

    def test_metal_of_another_net_over_a_row_kept_clear(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk_name):
                layout, native = _drawn(pdk_name)
                layout.cell.add("m4", native.rows[1].active, "y")
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape('clear("pair"): m4 of y crosses its span, its rows\' '),
                ):
                    layout.finish()

    def test_a_frame_that_states_no_clearance_isnt_read_for_one(self) -> None:
        """`finish` checks a frame's clearances only where it states one, as
        with a shield alone it reads no frame's metal for them; with one it
        checks it once (!1205's review)."""
        calls: list[object] = []
        real = techniques.uncleared_rows

        def counted(*args: Any, **kwargs: Any) -> list[str]:
            calls.append(args)
            return real(*args, **kwargs)

        with mock.patch.object(techniques, "uncleared_rows", counted):
            layout, native = _placed("gf180mcuD")
            layout.state(shield("ina", by="vss"))
            _lowered(layout, native, SHIELDED)
            layout.finish()
            self.assertEqual(calls, [])
            layout, _ = _drawn("gf180mcuD")
            layout.finish()
            self.assertEqual(len(calls), 1)

    def test_metal_of_a_placed_block_over_a_row_kept_clear(self) -> None:
        # The inverter's z and vdd, which aren't the pair's nets, as the
        # parent names them: centred on the pair, the span holds the
        # inverter's m3 columns of them, between its rows, beside its gates'
        # straps of a, which the parent names ina, the pair's net.
        layout, native = _with_inverter("gf180mcuD")
        layout.state(clear("pair"))
        child = layout.cell.place(
            "X1",
            layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk),
        )
        pair, box = native.rows[0].active, child.cell.bbox
        grid = layout.tech.grid
        child.move((pair.cx - box.cx) // grid * grid, (pair.cy - box.cy) // grid * grid)
        with self.assertRaisesRegex(
            LayoutError,
            re.escape('clear("pair"): m3 of vdd and z crosses its span, its rows\''),
        ):
            layout.finish()


def _switch_rows() -> Layout:
    """An NMOS switch of two fingers, M0, from out to vss, gated by g, above
    a tap of vss, on gf180mcuD: rows for `Layout.state`'s widths."""
    pdk = pdks.load("gf180mcuD")
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M0",
        core.nmos(w=units.um(4), l=core.min_length_nm, fingers=2),
        d="out",
        g="g",
        s="vss",
        b="vss",
    )
    block = netlist.build("switch", [inout("out"), inout("g"), ground("vss")])
    layout = Layout(block, pdk)
    case_drawing.rows(layout, "stated_switch.stk")
    return layout


class WidthsTest(unittest.TestCase):
    """A width, `Layout`'s `width`: its text and normal form, its
    refusals, each a LayoutError, what `Layout.state` refuses of it, and
    `finish`'s check of the cell's wires against it
    (`techniques.narrow_wires`)."""

    def test_the_statement_reads_one_way(self) -> None:
        # Its layers sorted, whatever collection names them, one bare.
        stated = width(("vss", "out"), 2400, layers=("m3", "m2"))
        self.assertEqual(
            str(stated), 'width(("out", "vss"), 2400, layers=("m2", "m3"))'
        )
        for layers in (
            ["m2", "m3"],
            {"m3", "m2"},
            frozenset(("m2", "m3")),
            (k for k in ("m3", "m2")),
            ("m3", "m2", "m3"),
        ):
            with self.subTest(layers=layers):
                self.assertEqual(width(("out", "vss"), 2400, layers=layers), stated)
        self.assertEqual(
            str(width("out", 2400, layers="m3")), 'width("out", 2400, layers="m3")'
        )
        self.assertEqual(
            width("out", 2400, layers=("m3",)), width("out", 2400, layers="m3")
        )
        # Without layers, every metal from m2 up.
        self.assertEqual(str(width("out", 2400)), 'width("out", 2400)')
        self.assertEqual(width("out", 2400, layers=None).layers, ())

    def test_layers_that_name_no_layer_are_refused(self) -> None:
        # An empty collection would read as the default, every metal from
        # m2 up, and isn't taken for it, nor is what isn't a layer's name.
        for layers, written in (
            ((), "()"),
            ([], "()"),
            (set(), "()"),
            (frozenset(), "()"),
            (iter(()), "()"),
            (("m3", 3), '("m3", 3)'),
            (("m3", ""), '("m3", "")'),
            (3, "3"),
        ):
            with self.subTest(layers=layers):
                message = re.escape(
                    f"layers={written}: name a metal, or metals, from m2 up"
                )
                with self.assertRaisesRegex(LayoutError, message):
                    width("out", 2400, layers=cast(tuple[str, ...], layers))

    def test_statements_written_wrongly(self) -> None:
        written: tuple[tuple[str | tuple[str, ...], object, object, str], ...] = (
            ((), 600, None, "name a net"),
            ("out", 0, None, "a width is a whole number of nm"),
            ("out", 1.5, None, "a width is a whole number of nm"),
            ("out", 600, ("",), "name a metal, or metals, from m2 up"),
            ("out", 600, (3,), "name a metal, or metals, from m2 up"),
        )
        for nets, nm, layers, message in written:
            with self.subTest(nets=nets, nm=nm, layers=layers):
                with self.assertRaisesRegex(LayoutError, message):
                    width(
                        nets,
                        cast(int, nm),
                        layers=cast("tuple[str, ...] | None", layers),
                    )

    def test_a_layer_that_no_width_sizes_is_refused(self) -> None:
        # m1, the contacts' stubs and straps and the rails, a cut, and a
        # layer that isn't one of the PDK's metals, naming the statement,
        # its net and the layer.
        for layer, message in (
            ("m1", r"m1 is no layer that a width sizes"),
            ("via2", r"via2 is a cut, not a metal"),
            ("m9", r"m9 is no metal of gf180mcuD"),
        ):
            with self.subTest(layer=layer):
                layout = _switch_rows()
                with self.assertRaisesRegex(
                    LayoutError, f'width\\("out", 1000, layers="{layer}"\\): {message}'
                ):
                    layout.state(width("out", 1000, layers=layer))

    def test_the_layout_refuses_a_net_sized_on_other_layers(self) -> None:
        layout = _switch_rows()
        layout.state(width("out", 1000))
        with self.assertRaisesRegex(
            LayoutError, "out is already sized on every metal from m2 up"
        ):
            layout.state(width("out", 1000, layers=("m3",)))
        # The same statement again is the one statement.
        layout.state(width("out", 1000))

    def test_the_layout_refuses_a_net_it_lacks_or_a_second_width(self) -> None:
        layout = _switch_rows()
        with self.assertRaisesRegex(LayoutError, "nothing is not a net"):
            layout.state(width("nothing", 1000))
        layout.state(width("out", 1000))
        with self.assertRaisesRegex(LayoutError, "out is already 1 um wide"):
            layout.state(width(("out", "vss"), 2000))

    def test_finish_checks_narrow_wires(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 1000)
        wide = Shape("m2", Rect(0, 0, 10_000, 1000), "a")
        pad = Shape("m2", Rect(0, 0, 380, 280), "a")
        cut = Shape("via1", Rect(60, 10, 320, 270), "a")
        narrow = Shape("m2", Rect(0, 5000, 10_000, 5280), "a")
        covered = Shape("m2", Rect(100, 300, 9000, 600), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [wide, pad, cut, covered], [stated]), []
        )
        problems = techniques.narrow_wires(tech, [wide, narrow], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("a's m2 at", problems[0])
        self.assertIn("0.28 um wide, less than 1 um", problems[0])
        bare = techniques.narrow_wires(
            tech, [Shape("m1", Rect(0, 0, 9000, 230), "a")], [stated]
        )
        self.assertIn("a has no metal on m2", bare[0])
        # A track of the least width with a via at each end: the cuts are two
        # groups, which no pad spans.
        track = Shape("m2", Rect(0, 0, 19_500, 280), "a")
        ends = [Shape("via1", Rect(x, 10, x + 260, 270), "a") for x in (60, 19_180)]
        problems = techniques.narrow_wires(tech, [wide, track, *ends], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("19.5", problems[0])
        # An array's pad, a group of cuts at their space, is no wire.
        array = [
            Shape("via1", Rect(60 + 520 * i, 60, 320 + 520 * i, 320), "a")
            for i in range(3)
        ]
        pad = Shape("m2", Rect(0, 50, 1420, 330), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [wide, pad, *array], [stated]), []
        )

    def test_a_stacks_pad_grown_to_its_least_area_is_no_wire(self) -> None:
        """A landing's stack under a column on a metal that the width leaves
        out, as a rail's one via1 cut and two via2 cuts above it, draws its
        m2 pad as the via1 cut's, lengthened along x to m2's least area,
        and the two via2 cuts', together: a pad, which the width doesn't
        size, though wider than the cuts and their enclosure."""
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 4000, layers=("m2", "m3"))
        wide = [
            Shape(layer, Rect(0, 2000, 10_000, 6000), "a") for layer in ("m2", "m3")
        ]
        stack = [
            Shape("via1", Rect(0, 50, 260, 310), "a"),
            Shape("via2", Rect(0, -210, 260, 50), "a"),
            Shape("via2", Rect(0, 310, 260, 570), "a"),
            Shape("m2", Rect(-130, -220, 390, 580), "a"),
        ]
        self.assertEqual(techniques.narrow_wires(tech, [*wide, *stack], [stated]), [])
        # Longer than that, it is a wire.
        longer = Shape("m2", Rect(-130, -220, 390, 1580), "a")
        problems = techniques.narrow_wires(tech, [*wide, *stack[:3], longer], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("0.52 um wide, less than 4 um", problems[0])

    def test_finish_checks_the_named_layers_alone(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        stated = techniques.widened("a", 1000, ("m3",))
        wide = Shape("m3", Rect(0, 0, 1000, 10_000), "a")
        narrow_m2 = Shape("m2", Rect(0, 5000, 10_000, 5280), "a")
        narrow_m3 = Shape("m3", Rect(5000, 0, 5280, 10_000), "a")
        self.assertEqual(techniques.narrow_wires(tech, [wide, narrow_m2], [stated]), [])
        problems = techniques.narrow_wires(tech, [wide, narrow_m3], [stated])
        self.assertEqual(len(problems), 1)
        self.assertIn("a's m3 at", problems[0])
        bare = techniques.narrow_wires(
            tech, [narrow_m2], [techniques.widened("a", 1000, ("m2", "m3"))]
        )
        self.assertEqual(len(bare), 2)
        self.assertIn(
            'width("a", 1000, layers=("m2", "m3")): a has no metal on m3 to size', bare
        )
        # A via's pad is metal on its layer, which the width sizes as the
        # array that sized wires meeting it hold, or leaves one cut's; but a
        # net with pads alone on the layers that it names, which no sized
        # wire meets, is one that it sizes nothing of.
        pad = Shape("m3", Rect(0, 0, 380, 380), "a")
        cut = Shape("via2", Rect(60, 60, 320, 320), "a")
        self.assertEqual(
            techniques.narrow_wires(tech, [pad, cut, narrow_m2], [stated]),
            ['width("a", 1000, layers="m3"): a has no wire on m3 to size'],
        )
        self.assertEqual(techniques.narrow_wires(tech, [pad, cut, wide], [stated]), [])


def _least_gap(shapes: Sequence[Shape], a: str, b: str, layer: str) -> int:
    """The least distance between ``a``'s and ``b``'s shapes on ``layer``,
    along x or along y, as finish measures it."""
    return min(
        max(
            s.rect.x0 - f.rect.x1,
            f.rect.x0 - s.rect.x1,
            s.rect.y0 - f.rect.y1,
            f.rect.y0 - s.rect.y1,
        )
        for f in shapes
        if f.layer == layer and f.net == a
        for s in shapes
        if s.layer == layer and s.net == b
    )


def _column(shapes: Collection[Shape], net: str) -> Rect:
    """``net``'s m3 column: its shapes on m3, joined."""
    return Rect.bounding(s.rect for s in shapes if s.layer == "m3" and s.net == net)


def _beside(shapes: Collection[Shape], column: Rect, by: str) -> Rect:
    """``by``'s nearest m3 right of ``column``."""
    return min(
        (
            s.rect
            for s in shapes
            if s.layer == "m3" and s.net == by and s.rect.x0 >= column.x1
        ),
        key=lambda r: r.x0,
    )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
