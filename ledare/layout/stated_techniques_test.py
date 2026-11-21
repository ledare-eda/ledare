"""The statements of techniques as `Layout`'s constructors make them and
`Layout.state` and `finish` hold them, whoever drew the cell: shield,
clear, spacing, the same metal and the waiver of unrelated conductors.
Their texts, their normal forms and the constructors' refusals, each a
LayoutError; what `Layout.state` refuses of the layout's schematic and rows,
and that it states none of several if one can't hold; and `finish`'s checks
of the drawn cell against them, on cells routed from graphs kept as text
(graph_texts.py) and on a placed block's metal; and the distance that the
lowering keeps of a spacing that the graph holds. The cells' graphs are the
pictures' that the pictures' statements_test and unrelated_conductors_test
drew, kept as text (testdata/shielded.txtpb, shielded_strapped.txtpb and
unrelated_fixed.txtpb, each naming the program that wrote it), so that
these tests outlive the pictures (stick_blocks.md, 7e)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from typing import cast

from ledare import units, units_pb2
from ledare.layout import cell as cells
from ledare.layout import child_cells, inverter_case, techniques
from ledare.layout import layout as layout_lib
from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    allow_unrelated_conductors,
    clear,
    row,
    same_metal,
    shield,
    spacing,
    tap,
)
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Spacing
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import (
    Intent,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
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
    native = layout.place_rows(
        tap("vss", name="top"),
        row("M1", name="pair", sd="down"),
        row("M2", name="other", sd="up"),
        gaps=[3000, 2000],
    )
    # No graph routes y: its pin is the strap of M2's gates.
    (strap,) = (
        s
        for s in layout.cell.shapes
        if s.net == "y" and s.layer == layout.tech.conductors[0]
    )
    layout.pin("y", strap.layer, strap.rect)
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


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def inverter(p: units_pb2.Length, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """An inverter, a block to place over the pair."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout_lib.layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    inverter_case.draw_inverter(layout)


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
    layout = Layout(block, pdk, child_cells.drawn(block, pdk, [inverter_layout]))
    native = layout.place_rows(
        row("M1", name="pair", sd="down"), tap("vss", name="ground"), gaps=[1000]
    )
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
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[0, 1000],
    )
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
            (("M1",), "none", "at least two devices"),
            (("M1", "M1"), "none", "at least two devices"),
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


def _column(shapes: Sequence[Shape], net: str) -> Rect:
    """``net``'s m3 column: its shapes on m3, joined."""
    return Rect.bounding(s.rect for s in shapes if s.layer == "m3" and s.net == net)


def _beside(shapes: Sequence[Shape], column: Rect, by: str) -> Rect:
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
    unittest.main()
