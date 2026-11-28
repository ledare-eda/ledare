"""Tests the Python `Layout` API (call-site attribution, read-once finish
collections, add/pin/statement constructor validation, child lookup,
transactions, snapshots, native-row Python API, and stated-value fields; kept
until Python `Layout` is deleted). All domain checks live in
`//ledare/layout:pairs_test`, `//ledare/layout/draw:draw_layout_finish_test`,
and `//ledare/layout/draw:draw_layout_rules_test`. A finished cell of
transistors is an inverter drawn as `inverter_case.draw_inverter` draws it: its
rows a stick diagram of rows alone (testdata/inverter_rows.stk), routed from
its graph kept as text."""

from __future__ import annotations

import collections
import dataclasses
import gc
import inspect
import random
import re
import sys
import unittest
from typing import Any, Protocol, cast

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import (
    _core,
    cell_pb2,
    inverter_case,
    layout_state,
    statements,
    subcells,
    techniques,
)
from ledare.layout.cell import NamedCut
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.choices import Choices, OrderTaken, RoomTaken, RoomVia
from ledare.layout.devices import primitives
from ledare.layout.geometry import covered
from ledare.layout.layout import (
    Cell,
    Layout,
    LayoutError,
    NativeRows,
    Ordered,
    Pin,
    Rect,
    Routed,
    Shape,
    Spaced,
    Transistors,
    Widened,
    _drawings,
    _stated_field,
    alike,
    frame,
    least_spaces,
    least_widths,
    no_matched_enclosures,
    parameters_no_matched_enclosures,
    parameters_pins_field,
    parameters_single_cuts,
    row,
    single_cuts,
    tap,
)
from ledare.layout.layout_test_pb2 import (
    Declined,
    Stated,
    TwiceDeclined,
    TwicePinned,
    TwiceStated,
    Unstated,
)
from ledare.layout.routing import graph_texts
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.parameters_pb2 import NoParameters
from ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
)


def _line(offset: int = 0) -> int:
    """The line of the call, `offset` lines on."""
    frame = inspect.currentframe()
    assert frame is not None and frame.f_back is not None
    return frame.f_back.f_lineno + offset


def _inverter_script(
    p: units_pb2.Length, pdk: pdk_lib.Pdk, extra_ports: str = ""
) -> str:
    w = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss"){extra_ports}])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * w}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
    """


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter with an NMOS `p` wide and a PMOS twice as wide."""
    return _inverter_script(p, pdk)


# Why the inverter leaves m3 and m4 open, as `inverter_case` says it.
_OPEN = "a parent routes over it on m4 and lands on its pins on m3"

# Why the inverter's vdd keeps single cuts on gf180mcuD, as `inverter_case`
# says it.
_SINGLE = (
    "the supply's landing and the output's access on the PMOS stand too near "
    "for the lowering to prove two cuts' pads apart on both: with vdd's one "
    "cut, y's vias hold two"
)


def _add(layout: Layout, layer: str, rect: Rect, net: str = "") -> None:
    """`rect` on `layer` of `net` written into `layout`'s cell, as a block
    draws a shape of its own."""
    layout.cell.add(layer, rect, net, cell_pb2.Shape.BLOCK)


def _pin(layout: Layout, net: str, layer: str, rect: Rect) -> None:
    """Port `net`'s pin on `rect` of `layer`, written into `layout`'s
    cell."""
    layout.cell.pin(net, layer, rect)


def _via(
    layout: Layout,
    net: str,
    x: int,
    y: int,
    bottom: str,
    top: str,
    landed: tuple[str, ...] = (),
    cuts: int = 1,
) -> None:
    """A stack of vias of `net` at (x, y) from `bottom` up to `top`, each
    cut `cuts` cuts in a row along x, its pads on the conductors `landed`
    standing on wires of the net, written into `layout`'s cell as its
    routing's, as `Layout.via` drew one (`primitives.via`, `row_regions`)."""
    tech = layout.tech
    regions = primitives.row_regions(tech, bottom, top, cuts, "x")
    for shape in primitives.via(
        tech, bottom, top, x, y, net, landed=landed, regions=regions
    ):
        layout.cell.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)


def _wire(
    layout: Layout, net: str, layer: str, start: tuple[int, int], end: tuple[int, int]
) -> None:
    """A wire of `net` on `layer` from `start` to `end`, along x or y, of
    the layer's least width taken up to an even number of grid steps,
    reaching half of it past its ends, written into `layout`'s cell as its
    routing's, as direct drawing drew one."""
    tech = layout.tech
    half = -(-tech.width(layer) // (2 * tech.grid)) * tech.grid
    (x0, y0), (x1, y1) = start, end
    rect = Rect(
        min(x0, x1) - half, min(y0, y1) - half, max(x0, x1) + half, max(y0, y1) + half
    )
    layout.cell.add(layer, rect, net, cell_pb2.Shape.GENERATED)


def _drawn_inverter(layout: Layout) -> NativeRows:
    """The inverter drawn as `inverter_case.draw_inverter` draws it,
    unfinished: on gf180mcuD with vdd's single cuts, its rows
    testdata/inverter_rows.stk, m3 and m4 left open, and routed from
    `inverter_case.ROUTING`."""
    if layout.pdk.name == "gf180mcuD":
        layout.state(single_cuts("vdd", why=_SINGLE))
    native = case_drawing.rows(layout, "inverter_rows.stk")
    layout.leave_open("m3", "m4", why=_OPEN)
    graph_texts.drawn(layout, inverter_case.ROUTING)
    return native


def inverter_layout(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The inverter at `p` on `pdk` (`_drawn_inverter`), finished."""
    layout = Layout(inverter(p, pdk), pdk)
    _drawn_inverter(layout)
    return layout.finish()


# Two inverters on one input, one 1 um wide and one `p` wide.
two = schematic_script(
    "two",
    """
    ports([inp("a"), out("y1"), out("y2"), supply("vdd"), ground("vss")])
    instance("X1", child("first"), a = "a", y = "y1", vdd = "vdd", vss = "vss")
    instance("X2", child("second"), a = "a", y = "y2", vdd = "vdd", vss = "vss")
    """,
    parameters=units_pb2.Length,
    children={"first": lambda _p, pdk: inverter(units.um(1), pdk), "second": inverter},
    module=__name__,
)


def _place_two(layout: Layout) -> None:
    """Places `two`'s inverters, the cells that their own layouts drew
    (`Cell.place`), X2 2 um to the right of X1, and joins them by net: a,
    vdd and vss each by the parent's own m4 wire across the cell, a pin,
    with a via down to each of its pins, one pitch apart below the lowest
    top of the pins, which all three reach there; y1 and y2 each its
    inverter's pin. Its shapes and pins are written into the cell, the
    wires and vias as its routing's."""
    x1, x2 = (
        layout.cell.place(
            name,
            layout.children.cell(name, layout.schematic.instance(name), layout.pdk),
        )
        for name in ("X1", "X2")
    )
    x2.place(left=x1.bbox.x1 + 2000, bottom=x1.bbox.y0)
    for k, placed in ((1, x1), (2, x2)):
        for pin in placed.pins("y"):
            _add(layout, pin.layer, pin.rect, f"y{k}")
            _pin(layout, f"y{k}", pin.layer, pin.rect)
    tech = layout.tech
    half = tech.width("m4") // 2
    pitch = 2 * (tech.width("m4") + tech.space("m4"))
    top = min(pin.rect.y1 for placed in (x1, x2) for pin in placed.pins())
    box = x1.bbox.union(x2.bbox)
    for k, net in enumerate(("a", "vdd", "vss"), start=1):
        y = tech.snap_down(top - k * pitch)
        for placed in (x1, x2):
            for pin in placed.pins(net):
                _via(layout, net, tech.snap_down(pin.rect.cx), y, pin.layer, "m4")
        _wire(layout, net, "m4", (box.x0 + half, y), (box.x1 - half, y))
        _pin(layout, net, "m4", Rect(box.x0, y - half, box.x1, y + half))


class _Drawing(Protocol):
    """What draws the inverter's cell at its parameters on a PDK, finished:
    one of the inverter's layouts above, which a parent's child cells name
    as their source."""

    __name__: str

    def __call__(self, p: units_pb2.Length, pdk: pdk_lib.Pdk, /) -> Cell: ...


def _child(drawing: _Drawing, params: units_pb2.Length, pdk: pdk_lib.Pdk) -> ChildCell:
    """The inverter's cells that `drawing` draws from `params` on `pdk`, as
    a parent is given them, their source named after it."""
    return ChildCell(
        inverter, params, drawing(params, pdk).library(pdk.name), drawing.__name__
    )


def _two_children(
    p: units_pb2.Length,
    pdk: pdk_lib.Pdk,
    second: _Drawing = inverter_layout,
) -> ChildCells:
    """The cells of `two`'s inverters at `p`: X1's, 1 um wide, drawn by
    `inverter_layout`, and X2's, `p` wide, by `second`."""
    return ChildCells(
        [_child(inverter_layout, units.um(1), pdk), _child(second, p, pdk)]
    )


def _two(
    p: units_pb2.Length,
    pdk: pdk_lib.Pdk,
    second: _Drawing = inverter_layout,
) -> Layout:
    """A layout of `two` at `p`, given its inverters' cells, X2's drawn by
    `second`."""
    return Layout(two(p, pdk), pdk, _two_children(p, pdk, second))


# Two inverters 1 um wide in a chain, X1 driving X2 through mid.
chain = schematic_script(
    "chain",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("inv"), a = "a", y = "mid", vdd = "vdd", vss = "vss")
    instance("X2", child("inv"), a = "mid", y = "y", vdd = "vdd", vss = "vss")
    """,
    children={"inv": lambda _p, pdk: inverter(units.um(1), pdk)},
    module=__name__,
)


@schematic_script
def nfet(p: NoParameters, pdk: pdk_lib.Pdk) -> str:
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inout("d"), inp("g"), ground("s")])
        nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = 1000, l = {length})
    """


def _differential(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair M1, M2 on tail M0, declared a symmetric pair."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("y"), ground("vss"), out("x")]
    return netlist.build("differential", ports)


class PairsTest(unittest.TestCase):
    """Python `row(...)` call-site source-line capture on `Layout.place_rows`
    (kept until Python `Layout` is deleted). All domain schematic-pair tests
    live in `//ledare/layout:pairs_test`."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def test_a_problem_names_the_source_and_declaration_of_its_row(self) -> None:
        """The line of code that declared the row, then the row as it was
        declared; and nothing is drawn."""
        block = _differential(self.pdk)
        layout = Layout(block, self.pdk)
        line = _line(2)
        rows = (
            row("M1 | M0", name="pair", sd="up"),
            row("M2", name="single", sd="up"),
            tap("vss", name="ground"),
        )
        with self.assertRaises(LayoutError) as raised:
            layout.place_rows(*rows)
        self.assertEqual(
            str(raised.exception),
            f'{block.name}: layout_test.py:{line}: row("M1 | M0", sd="up", '
            'name="pair"): M1 is mirrored to M0, but the schematic pairs it with '
            f'M2; layout_test.py:{line + 1}: row("M2", sd="up", name="single"): '
            "the schematic pairs M2 with M1, but M2 is in no row with an axis",
        )
        self.assertEqual(layout.describe(), "")
        self.assertEqual(list(layout.cell.flat()), [])
        self.assertEqual(layout.drawn, {})


class _Counting:
    """The layout's own state (`_core.DrawState`), the calls of each of its
    methods counted."""

    def __init__(self, state: Any) -> None:
        self.state = state
        self.calls: collections.Counter[str] = collections.Counter()

    def __getattr__(self, name: str) -> Any:
        self.calls[name] += 1
        return getattr(self.state, name)


class FinishTest(unittest.TestCase):
    """Python `_core.DrawState` read-count caching in `Layout.finish` (kept
    until Python `Layout` is deleted). All domain finish, wide-stub, passive
    substrate, and hierarchy tests live in
    `//ledare/layout/draw:draw_layout_finish_test`."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(inverter(units.um(1), self.pdk), self.pdk)

    def _fails(self, *messages: str) -> str:
        with self.assertRaises(LayoutError) as caught:
            self.layout.finish()
        text = str(caught.exception)
        for message in messages:
            self.assertRegex(text, message)
        self.assertFalse(self.layout.cell.frozen)
        return text

    def test_its_checks_read_each_collection_once(self) -> None:
        """The checks of the routing's names and of the devices drawn read
        each collection of the layout's own state once, not once a
        statement, a name or a device, as each read is a value made anew
        (!1239's review: checking 500, 1,000 and 2,000 orders took 20, 81 and
        328 ms, making the orders found again at each)."""
        case_drawing.rows(
            self.layout, "nmos.stk", text=case_drawing.picture("MN\ntap vss", sd="down")
        )
        self.layout._stated = [Ordered(f"a{i}", f"b{i}", "above") for i in range(500)]
        self.layout._draw.took_found(frozenset({"v"}), (), ())
        counting = _Counting(self.layout._draw)
        layout: Any = self.layout
        layout._draw = counting
        self.assertEqual(len(self.layout._unfound_names()), 500)
        # The statements twice, its own read and `single_cuts`'; the rest
        # once each, however many orders.
        reads = {"stated": 2, "orders_found": 1, "vias_found": 1, "lowerings": 1}
        for name, count in reads.items():
            self.assertEqual(counting.calls[name], count, name)
        counting.calls.clear()
        self._fails("port")
        self.assertEqual(counting.calls["drawn"], 1)


class ShapesTest(unittest.TestCase):
    """Python `Layout.add` and `Layout.pin` API validation (kept until Python
    `Layout` is deleted). All domain G13 finish-outcome, least-space, and gate
    keep-off tests live in `//ledare/layout/draw:draw_layout_rules_test`."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(inverter(units.um(1), self.pdk), self.pdk)

    def test_add_checks_layers_and_nets(self) -> None:
        with self.assertRaisesRegex(LayoutError, "gf180mcuD has no layer 'li'"):
            self.layout.add("li", Rect(0, 0, 100, 100), "a")
        with self.assertRaisesRegex(LayoutError, r"inverter_\w+ has no net 'b'"):
            self.layout.add("m1", Rect(0, 0, 100, 100), "b")
        self.layout.add("nwell", Rect(0, 0, 1000, 1000))
        self.assertEqual(len(self.layout.cell.shapes), 1)

    def test_pins_are_ports_on_metal(self) -> None:
        with self.assertRaisesRegex(LayoutError, r"inverter_\w+ has no port 'x'"):
            self.layout.pin("x", "m1", Rect(0, 0, 100, 100))
        with self.assertRaisesRegex(
            LayoutError, "gf180mcuD has no pin layer for 'poly'"
        ):
            self.layout.pin("a", "poly", Rect(0, 0, 100, 100))
        self.layout.pin("a", "m2", Rect(0, 0, 100, 100))
        self.assertEqual(self.layout.cell.pins, [Pin("a", "m2", Rect(0, 0, 100, 100))])


class AlikeTest(unittest.TestCase):
    """Python `alike(...)` constructor validation for malformed gaps (kept until
    Python `Layout` is deleted). Pre-row refusal and finished `gaps_alike` width
    recording live in `//ledare/layout/draw:draw_layout_rules_test`."""

    WHY = "the test's subject"

    def test_a_malformed_gap_is_refused_as_given(self) -> None:
        # Each gap is two names, the row above and the row below: a gap of
        # another arity, or that names a row by something else than a name,
        # is refused by the statement's own refusal, which says it as given.
        for gap in (
            ("a",),
            ("a", "b", "c"),
            ("a", 1),
            ("", "b"),
            ("a", " "),
            "ab",
        ):
            with self.subTest(gap=gap):
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(f"{gap!r}: name a gap by the row above it and "),
                ):
                    alike(cast(Any, gap), ("c", "d"), why=self.WHY)


class StatedValuesTest(unittest.TestCase):
    """A statement's values as a block gives them: its own check refuses
    one whose values its kind can't hold, and `state`'s checks of one
    statement against the others of its call read only those that their
    own checks pass (proposals/done/lowering_in_rust.md, Exactness)."""

    def setUp(self) -> None:
        pdk = pdk_lib.load("sky130A")
        self.layout = Layout(inverter(units.um(1), pdk), pdk)
        inverter_case.place_inverter(self.layout)

    def test_a_statement_that_its_kind_cant_hold_is_refused_by_its_own_check(
        self,
    ) -> None:
        # What passes the Python's checks but no message holds: an int past
        # 64 bits, and an order's layers that aren't names.
        for statement, words in (
            (
                Spaced(("a",), ("y",), 2**63),
                'spacing("a", "y", times=9223372036854775808): times='
                "9223372036854775808 passes the 64 bits that a statement's "
                "message holds",
            ),
            (
                Widened(("a",), 2**63),
                'width("a", 9223372036854775808): 9223372036854775808 passes '
                "the 64 bits that a statement's message holds",
            ),
            (
                Ordered("p", "q", "below", cast(Any, (3,))),
                "order('p', 'q', 'below', layers=(3,)): layers=(3,): name each "
                "layer by its name",
            ),
        ):
            with self.subTest(statement=str(statement)):
                with self.assertRaises(LayoutError) as refused:
                    self.layout.state(statement)
                self.assertEqual(
                    str(refused.exception), f"{self.layout.schematic.name}: {words}"
                )
        # One short of the bound passes its check.
        self.assertEqual(techniques.stated_problem(Widened(("a",), 2**63 - 1)), "")

    def test_a_later_statement_built_by_hand_is_refused_in_its_own_words(
        self,
    ) -> None:
        # The width of a is checked against the others of the call, which
        # read the later one only once its own check passes: the call is
        # refused in the later one's words.
        with self.assertRaises(LayoutError) as refused:
            self.layout.state(
                techniques.widened("a", 600), Widened(("a",), cast(int, 1.5))
            )
        self.assertEqual(
            str(refused.exception),
            f'{self.layout.schematic.name}: width("a", 1.5): 1.5: a width is a '
            "whole number of nm, more than 0",
        )
        self.assertEqual(self.layout._stated, [])

    def test_widths_compare_their_layers_as_python_does(self) -> None:
        # A tuple and a list of the same layers, or a set and a list, are
        # two Python values, which `state` compares by Python's `==`: two
        # widths that size a's wires otherwise. Two sets of the same
        # layers are one value, whatever their order.
        schematic = self.layout.schematic
        for one, other in ((("m2",), ["m2"]), ({"m2"}, ["m2"])):
            a = Widened(("a",), 600, cast(Any, one))
            b = Widened(("a",), 600, cast(Any, other))
            with self.subTest(one=one, other=other):
                with self.assertRaises(LayoutError) as refused:
                    self.layout.state(a, b)
                said = str(refused.exception)
                self.assertTrue(said.startswith(f"{schematic.name}: "), said)
                self.assertIn("already sized on m2", said)
        self.layout.state(
            Widened(("a",), 600, cast(Any, {"m2", "m3"})),
            Widened(("a",), 600, cast(Any, {"m3", "m2"})),
        )
        # Equal, they are stated once.
        self.assertEqual(len(self.layout._stated), 1)


class PlainStatementsTest(unittest.TestCase):
    """`state` takes statements of statements.py's classes themselves,
    which are final, their strs `str` itself: the check's semantics are the
    crate's, on such plain values, and it refuses any other with a
    TypeError that says what it is, stating none of the call's statements
    (proposals/done/procedural_layouts.md, the user's decision 16)."""

    def setUp(self) -> None:
        pdk = pdk_lib.load("sky130A")
        self.layout = Layout(inverter(units.um(1), pdk), pdk)
        inverter_case.place_inverter(self.layout)

    def refusal(self, *stated: object) -> str:
        """The words of `state`'s TypeError of `stated`, of the layout and
        of a snapshot of it alike."""
        with self.assertRaises(TypeError) as refused:
            self.layout.state(*cast(Any, stated))
        with self.assertRaises(TypeError) as again:
            self.layout.snapshot().state(*cast(Any, stated))
        self.assertEqual(str(again.exception), str(refused.exception))
        self.assertEqual(self.layout._stated, [])
        return str(refused.exception)

    def test_a_statement_of_a_subclass_or_of_no_class_is_refused(self) -> None:
        class Mine(statements.LeastWidths):
            pass

        self.assertEqual(
            self.refusal(
                least_widths("a", layers="m3", why="the test's"),
                Mine(("a",), ("m3",), "the test's too"),
            ),
            "Mine subclasses LeastWidths: Layout.state takes statements of "
            "statements.py's classes themselves, which are final",
        )
        self.assertEqual(
            self.refusal("shield"),
            "str is no statement: Layout.state takes statements of "
            "statements.py's classes",
        )

    def test_a_str_of_a_subclass_of_str_is_refused(self) -> None:
        class Name(str):
            pass

        for statement, field in (
            (statements.Shielded("a", Name("vss")), "Shielded.by"),
            (statements.SingleCuts((Name("a"),), "the test's"), "SingleCuts.nets"),
            (
                statements.Alike(
                    ((Name("vdd"), "pmos"), ("nmos", "vss")), "the test's"
                ),
                "Alike.gaps",
            ),
            (statements.Cleared(("pmos", Name("nmos"))), "Cleared.rows"),
        ):
            with self.subTest(field):
                self.assertEqual(
                    self.refusal(statement),
                    f"{field} holds a Name, a subclass of str: Layout.state "
                    "takes a statement's strs as str itself",
                )
        # Its own name, a str's, is the str's.
        self.layout.state(statements.Shielded("a", str(Name("vss"))))


class StatedFieldTest(unittest.TestCase):
    """The framework finds what a block's parameters state by its type, in
    their one top-level repeated field of it (`_stated_field`), and each
    finder refuses two such fields in its own words."""

    def test_finds_the_one_top_level_repeated_field(self) -> None:
        def refusal(count: int, fields: str) -> str:
            return f"{count} fields: {fields}"

        for params, found in (
            (Stated(), "single_cuts"),
            (NoParameters(), None),
            (Declined(), None),
            # A field alone, or a child block's, is no statement of this one.
            (Unstated(), None),
        ):
            with self.subTest(type(params).__name__):
                self.assertEqual(
                    _stated_field(params, ParametersSingleCuts, refusal), found
                )
        with self.assertRaises(LayoutError) as refused:
            _stated_field(TwiceStated(), ParametersSingleCuts, refusal)
        self.assertEqual(str(refused.exception), "2 fields: first, second")

    def test_each_finder_refuses_two_fields_in_its_words(self) -> None:
        self.assertIs(_drawings, subcells.drawings)
        self.assertIs(_stated_field, statements._stated_field)
        self.assertIs(parameters_single_cuts, statements.parameters_single_cuts)
        self.assertIs(parameters_pins_field, statements.parameters_pins_field)
        self.assertIs(
            parameters_no_matched_enclosures,
            statements.parameters_no_matched_enclosures,
        )
        for find, message in (
            (
                lambda: parameters_single_cuts(TwiceStated()),
                "the parameters have 2 fields of single cuts (first, second): "
                "a block states them in one top-level repeated "
                "ledare.SingleCuts field",
            ),
            (
                lambda: parameters_no_matched_enclosures(TwiceDeclined()),
                "the parameters have 2 fields of matched devices' least "
                "enclosures (first, second): a block states them in one "
                "top-level repeated ledare.NoMatchedEnclosures field",
            ),
            (
                lambda: parameters_pins_field(TwicePinned(), "twice_pinned_layout"),
                "twice_pinned_layout: the parameters have 2 fields of stated "
                "pins (first, second): a block states where its pins stand in "
                "one top-level repeated ledare.EdgePin field",
            ),
        ):
            with self.subTest(message):
                with self.assertRaises(LayoutError) as refused:
                    find()
                self.assertEqual(str(refused.exception), message)

    def test_parameters_state_their_no_matched_enclosures(self) -> None:
        """A block's parameters' one repeated `ledare.NoMatchedEnclosures` field
        gives its statements, its devices sorted; none where it has no such
        field; two such fields are refused; and a statement without a reason
        is refused as written."""
        p = Declined()
        p.no_matched_enclosures.add(devices=["M2", "M1"], why="the test's subject")
        p.no_matched_enclosures.add(why="every matched device")
        self.assertEqual(
            parameters_no_matched_enclosures(p),
            (
                no_matched_enclosures(("M1", "M2"), why="the test's subject"),
                no_matched_enclosures(why="every matched device"),
            ),
        )
        self.assertEqual(parameters_no_matched_enclosures(Declined()), ())
        self.assertEqual(parameters_no_matched_enclosures(NoParameters()), ())
        with self.assertRaisesRegex(
            LayoutError,
            r"the parameters have 2 fields of matched devices' least enclosures "
            r"\(first, second\)",
        ):
            parameters_no_matched_enclosures(TwiceDeclined())
        with self.assertRaisesRegex(LayoutError, "say why the devices keep"):
            no_matched_enclosures("M1", why=" ")

    def test_parameters_state_their_single_cuts(self) -> None:
        p = Stated(w=units.um(1))
        p.single_cuts.add(nets=["a"], why="the test's subject")
        stated = (single_cuts("a", why="the test's subject"),)
        self.assertEqual(parameters_single_cuts(p), stated)
        at = Stated()
        at.single_cuts.add(nets=["a"], why="w", at=["v2", "v1"])
        self.assertEqual(
            parameters_single_cuts(at), (single_cuts("a", at=("v1", "v2"), why="w"),)
        )
        self.assertEqual(parameters_single_cuts(Stated()), ())
        self.assertEqual(parameters_single_cuts(NoParameters()), ())
        with self.assertRaisesRegex(
            LayoutError,
            r"the parameters have 2 fields of single cuts \(first, second\)",
        ):
            parameters_single_cuts(TwiceStated())


class HierarchyTest(unittest.TestCase):
    """Python `Layout.children.cell` lookup refusals (kept until Python
    `Layout` is deleted). All domain hierarchy tests live in
    `//ledare/layout/draw:draw_layout_finish_test`."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_blocks_need_their_cells(self) -> None:
        """A block is placed as the cell that its own layout drew, given
        to the layout at the parameters that the schematic gave it: none
        given, or at other parameters, the instance and the fix are
        named."""

        def placing(children: ChildCells | None) -> None:
            """`two`'s X2 placed, at 3 um, on a layout given `children`."""
            drawing = Layout(two(units.um(3), self.pdk), self.pdk, children)
            drawing.cell.place(
                "X2",
                drawing.children.cell("X2", drawing.schematic.instance("X2"), self.pdk),
            )

        with self.assertRaisesRegex(
            LayoutError,
            r"X2 \(inverter_\w+\) is a block of inverter's, and no cells of it "
            r"are given at the parameters that the schematic gave it\. A layout "
            r"places a block as the cell that the block's own layout drew",
        ):
            placing(None)
        other = ChildCells([_child(inverter_layout, units.um(2), self.pdk)])
        with self.assertRaisesRegex(
            LayoutError, "its cells are given at other parameters, from inverter_layout"
        ):
            placing(other)


class TransactionTest(unittest.TestCase):
    """A step drawn as one transaction (`Layout.transaction`), on `two`'s
    layout with its inverters placed, the cells that their layouts drew."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = _two(units.um(2), self.pdk)
        _place_two(self.layout)

    def test_a_failure_reaches_no_cell(self) -> None:
        # Writes to the copy's own cell and to a placed block's, a frozen
        # cell's list, as a mistake might write it, before the step fails:
        # neither reaches the layout, nor the child's cell that its children
        # give, which another layout would place, as every cell is the
        # copy's own.
        child = self.layout.cell.instances[0].cell
        shapes = list(child.shapes)
        before = layout_state.state(self.layout)
        with (
            self.assertRaisesRegex(LayoutError, "refused"),
            self.layout.transaction() as drawing,
        ):
            drawing.cell.instances[0].cell.shapes.append(
                Shape("m1", Rect(0, 0, 10, 10))
            )
            drawing.cell.add("m2", Rect(0, 0, 500, 500), "a", cell_pb2.Shape.BLOCK)
            raise LayoutError("refused")
        self.assertIs(self.layout.cell.instances[0].cell, child)
        self.assertEqual(child.shapes, shapes)
        self.assertEqual(layout_state.state(self.layout), before)

    def test_a_failure_after_a_lowering_leaves_none_of_its_records(self) -> None:
        """A step that applies what a lowering drew, with records of every
        kind (wires to the edges and meeting, cuts kept, vias, named cuts,
        orders and a reserved pad), then fails: the copy holds the records, and the layout holds
        none of them, every field as it was (!1239's review)."""
        before = layout_state.state(self.layout)
        wire = Shape("m2", Rect(0, 0, 1000, 280), "a")
        room = Shape("m2", Rect(0, 0, 600, 600), "a")
        by = self.layout.tech.end_room_growth("m2")
        with (
            self.assertRaisesRegex(LayoutError, "refused"),
            self.layout.transaction() as drawing,
        ):
            drawing.apply(
                Routed(
                    drawing.snapshot(),
                    (wire,),
                    to_edges=(("w", "top", wire),),
                    meeting=(("top", wire),),
                    cuts_kept=(("v", "no room"),),
                    vias_found=frozenset({"v"}),
                    named_cuts=(NamedCut("v", wire),),
                    orders_found=(Ordered("a", "y", "above"),),
                    end_rooms=(room,),
                )
            )
            self.assertEqual(drawing._lowerings, 1)
            self.assertEqual(drawing._to_edges, [("w", "top", wire)])
            self.assertEqual(drawing._meeting, [("top", wire)])
            self.assertEqual(drawing._cuts_kept, {"v": "no room"})
            self.assertEqual(drawing._vias_found, {"v"})
            self.assertEqual(drawing._named_cuts, [NamedCut("v", wire)])
            self.assertEqual(drawing._orders_found, {Ordered("a", "y", "above")})
            self.assertEqual(drawing._reserved_pads, [Rect(by, by, 600 - by, 600 - by)])
            raise LayoutError("refused")
        self.assertEqual(layout_state.state(self.layout), before)
        self.assertEqual(self.layout._lowerings, 0)

    def test_a_failure_reaches_no_cell_that_the_children_made(self) -> None:
        # The copy's children find the copy's own cell of X1, the one that
        # it places; a write to it, before the step fails, reaches neither
        # the layout's cell of X1 nor the one that its children give again.
        block = self.layout.schematic.instance("X1")
        child = self.layout.children.cell("X1", block, self.pdk)
        shapes = list(child.shapes)
        before = layout_state.state(self.layout)
        with (
            self.assertRaisesRegex(LayoutError, "refused"),
            self.layout.transaction() as drawing,
        ):
            found = drawing.children.cell("X1", block, self.pdk)
            self.assertIs(found, drawing.cell.instances[0].cell)
            found.shapes.append(Shape("m1", Rect(0, 0, 10, 10)))
            raise LayoutError("refused")
        self.assertIs(self.layout.children.cell("X1", block, self.pdk), child)
        self.assertEqual(child.shapes, shapes)
        self.assertEqual(layout_state.state(self.layout), before)

    def test_the_copy_refuses_any_use_once_committed(self) -> None:
        # The layout took the copy's state, which the two would share: the
        # copy refuses any use, and the layout draws on.
        with self.layout.transaction() as drawing:
            drawing.cell.add("m2", Rect(0, 0, 500, 500), "a", cell_pb2.Shape.BLOCK)
        with self.assertRaisesRegex(LayoutError, "was committed"):
            drawing.add("m2", Rect(1000, 0, 1500, 500), "a")
        with self.assertRaisesRegex(LayoutError, "was committed"):
            drawing.cell.add("m2", Rect(1000, 0, 1500, 500), "a")
        self.assertIn(Shape("m2", Rect(0, 0, 500, 500), "a"), self.layout.cell.shapes)
        # The layout draws on, its state whole: what it draws reaches its
        # snapshot, which reads its rules and cell.
        drawn = self.layout.cell.add(
            "m2", Rect(1000, 0, 1500, 500), "a", cell_pb2.Shape.BLOCK
        )
        self.assertIn(drawn, self.layout.snapshot().shapes)

    def test_a_finished_layout_draws_no_transaction(self) -> None:
        self.layout.finish()
        with (
            self.assertRaisesRegex(LayoutError, "the layout is finished"),
            self.layout.transaction(),
        ):
            pass

    def test_the_layouts_state_reads_its_rules(self) -> None:
        # A rule of the PDK's that a step changed, which the copy shares, is
        # a change of the layout's state.
        before = layout_state.state(self.layout)
        metals = self.layout.tech.rules.metals
        last = metals[-1]
        del metals[-1]
        try:
            self.assertNotEqual(layout_state.state(self.layout), before)
        finally:
            metals.append(last)
        self.assertEqual(layout_state.state(self.layout), before)

    def test_the_layouts_state_reads_a_cells_geometry_apart_from_its_records(
        self,
    ) -> None:
        # A record that its `__dict__` names as a field of its geometry
        # hides none of it.
        vars(self.layout.cell)["shapes"] = []
        before = layout_state.state(self.layout)
        self.layout.cell.add("m2", Rect(0, 0, 500, 500), "a")
        self.assertNotEqual(layout_state.state(self.layout), before)

    def test_the_layouts_state_reads_its_instances(self) -> None:
        # An instance's transform, a field of the extension's object, that a
        # step moved is a change of the layout's state.
        before = layout_state.state(self.layout)
        instance = self.layout.cell.instances[0]
        placed = instance.transform
        instance.transform = placed.moved(10, 0)
        try:
            self.assertNotEqual(layout_state.state(self.layout), before)
        finally:
            instance.transform = placed
        self.assertEqual(layout_state.state(self.layout), before)


class NativeRowsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        self.rows = (row("M1", name="device", sd="up"), tap("s", name="ground"))

    @staticmethod
    def _place(target: Layout, method: str) -> None:
        """Places the inverter's rows in `target`, a layout of `inverter`,
        with `method`: with `place_rows`, its PMOS above its NMOS; with
        `place_frames`, side by side, each beside the tap of its bulk."""
        pmos = (tap("vdd", name="vdd"), row("MP", name="pmos", sd="up"))
        nmos = (row("MN", name="nmos", sd="down"), tap("vss", name="vss"))
        if method == "place_rows":
            target.place_rows(*pmos, *nmos)
        else:
            target.place_frames(
                frame("pull_up", *pmos), frame("pull_down", *nmos), align="bottom"
            )

    def test_native_rows_register_fingers_but_export_no_ports(self) -> None:
        """And describe themselves, as the layout describes what it drew."""
        self.assertEqual(self.layout.describe(), "")
        native = self.layout.place_rows(*self.rows)
        self.assertEqual(self.layout.drawn, {"M1": 1})
        self.assertFalse(self.layout.cell.pins)
        self.assertEqual(tuple(self.layout.cell.shapes), native.shapes)
        with self.assertRaisesRegex(LayoutError, "port d, g, s has no pin"):
            self.layout.finish()
        self.assertIn("Native rows", self.layout.describe())
        self.assertEqual(self.layout.describe(), native.description)

    def test_describe_reports_taps_on_the_final_rows_and_frames(self) -> None:
        for method in ("place_rows", "place_frames"):
            with self.subTest(method=method):
                target = Layout(inverter(units.um(1), self.pdk), self.pdk)
                self._place(target, method)
                first = target.native_rows
                assert first is not None
                before = target.describe()
                gaps = [
                    first.rows[i].envelope.y0 - first.rows[j].envelope.y1 + 500
                    for i, j in first.adjacent
                ]
                final = target._widened(gaps, [1000] * len(first.frame_gaps))
                self.assertNotEqual(before, target.describe())
                self.assertEqual(target.describe(), final.description)
                self.assertEqual(target.describe().count("tap distance "), 2)
                for r in final.rows:
                    if not isinstance(r.declaration, Transistors):
                        continue
                    assert r.tap_distance is not None
                    self.assertIn(r.tap_distance.describe(), target.describe())
                    self.assertIn("furthest point (", r.tap_distance.describe())
                    self.assertIn("held by tap row ", r.tap_distance.describe())

    def test_a_snapshot_places_the_rows_again_as_the_layout_would(self) -> None:
        """`Snapshot.widened` is what `_widened` would place, the snapshot's
        shapes and extent those of the layout placed so, and the layout
        stays as it was; applied, the rows stand where the snapshot placed
        them, and the layout is as `_widened` would leave it."""
        for method in ("place_rows", "place_frames"):
            with self.subTest(method=method):
                target = Layout(inverter(units.um(1), self.pdk), self.pdk)
                twin = Layout(inverter(units.um(1), self.pdk), self.pdk)
                self._place(target, method)
                self._place(twin, method)
                first = target.native_rows
                assert first is not None
                gaps = [
                    first.rows[i].envelope.y0 - first.rows[j].envelope.y1 + 500
                    for i, j in first.adjacent
                ]
                apart = [1000] * len(first.frame_gaps)
                shapes = list(target.cell.shapes)
                snapshot = target.snapshot()
                widened = snapshot.widened(gaps, apart)
                self.assertIs(target.native_rows, first)
                self.assertEqual(target.cell.shapes, shapes)
                self.assertEqual(snapshot.shapes, tuple(shapes))
                moved = twin._widened(gaps, apart)
                assert widened.native_rows is not None
                self.assertEqual(widened.native_rows.shapes, moved.shapes)
                self.assertEqual(widened.shapes, tuple(twin._drawn_shapes()))
                self.assertEqual(widened.extent, twin._extent())
                target.apply(Routed(widened, ()))
                self.assertIs(target.native_rows, widened.native_rows)
                self.assertEqual(target.cell.shapes, twin.cell.shapes)
                self.assertEqual(target.describe(), twin.describe())

    def test_apply_draws_what_a_lowering_drew_on_a_snapshot(self) -> None:
        """Its shapes, as generated routing, its exports' pins and what
        `finish` reads of it, and its choices' values, which the layout keeps
        one a lowering in the order lowered (`lowered_choices`); once only,
        and only on the layout as the snapshot read it."""
        self.layout.place_rows(*self.rows)
        snapshot = self.layout.snapshot()
        wire = Shape("m2", Rect(0, 0, 1000, 280), "d")
        first = Choices(
            rooms=(
                RoomTaken(
                    "v",
                    (RoomVia("v", "d", frozenset({"via1"})),),
                    "x",
                    "auto",
                    "v",
                    False,
                ),
            )
        )
        routed = Routed(
            snapshot,
            (wire,),
            pins=(("d", wire),),
            cuts_kept=(("v", "no room"),),
            vias_found=frozenset({"v"}),
            choices=first,
        )
        count = len(self.layout.cell.shapes)
        self.layout.apply(routed)
        self.assertEqual(self.layout.cell.shapes[count:], [wire])
        self.assertEqual(self.layout.cell.shapes[-1].source, cell_pb2.Shape.GENERATED)
        self.assertEqual([p.net for p in self.layout.cell.pins], ["d"])
        self.assertEqual(self.layout._cuts_kept, {"v": "no room"})
        self.assertEqual(self.layout._vias_found, {"v"})
        self.assertEqual(self.layout._lowerings, 1)
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            self.layout.apply(routed)
        later = self.layout.snapshot()
        self.layout.cell.add("m1", Rect(0, 0, 230, 230), "s", cell_pb2.Shape.BLOCK)
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            self.layout.apply(Routed(later, (wire,)))
        self.assertEqual(self.layout._lowerings, 1)
        # A second lowering's report after the first's, and none of those
        # refused: a layout that kept the last alone would give (second,),
        # one that kept them before the check (first, first, later's).
        second = Choices(
            orders=(OrderTaken(Ordered("d", "s", "left of"), open=True, stated=False),)
        )
        self.assertEqual(self.layout.lowered_choices, (first,))
        self.layout.apply(Routed(self.layout.snapshot(), (), choices=second))
        self.assertEqual(self.layout.lowered_choices, (first, second))

    def test_a_failed_apply_leaves_the_writes_before_it(self) -> None:
        """An end room on a layer that the PDK doesn't know fails `apply`
        after it has written the shapes, the wire to the edge, the cut kept,
        the choices, the count and the via found, which a caller that
        applies directly (`lowered`) then sees, as the fields that held them
        were written; no pad is reserved (!1239's review)."""
        self.layout.place_rows(*self.rows)
        wire = Shape("m2", Rect(0, 0, 1000, 280), "d")
        routed = Routed(
            self.layout.snapshot(),
            (wire,),
            to_edges=(("w", "top", wire),),
            cuts_kept=(("v", "no room"),),
            vias_found=frozenset({"v"}),
            end_rooms=(Shape("no layer", Rect(0, 0, 500, 500), "d"),),
        )
        count = len(self.layout.cell.shapes)
        with self.assertRaises(Exception):  # noqa: B017
            self.layout.apply(routed)
        self.assertEqual(self.layout.cell.shapes[count:], [wire])
        self.assertEqual(self.layout._to_edges, [("w", "top", wire)])
        self.assertEqual(self.layout._cuts_kept, {"v": "no room"})
        self.assertEqual(self.layout._vias_found, {"v"})
        self.assertEqual(self.layout._lowerings, 1)
        self.assertEqual(len(self.layout.lowered_choices), 1)
        self.assertEqual(self.layout._reserved_pads, [])

    def test_a_failed_order_leaves_the_writes_before_it(self) -> None:
        """An order whose layers are an unhashable list, after a valid one,
        fails `apply` as the set of orders found failed: after the count, the
        via found and the first order are written, which a direct caller then
        sees, and before the named cuts (!1239's re-check)."""
        self.layout.place_rows(*self.rows)
        cut = Shape("via1", Rect(0, 0, 260, 260), "d")
        first = Ordered("a", "b", "above")
        routed = Routed(
            self.layout.snapshot(),
            (),
            vias_found=frozenset({"v"}),
            orders_found=(first, Ordered("c", "d", "above", cast(Any, ["m2"]))),
            named_cuts=(NamedCut("v", cut),),
        )
        with self.assertRaises(TypeError):
            self.layout.apply(routed)
        self.assertEqual(self.layout._lowerings, 1)
        self.assertEqual(self.layout._vias_found, {"v"})
        self.assertEqual(self.layout._orders_found, {first})
        self.assertEqual(self.layout._named_cuts, [])

    def test_apply_refuses_a_result_once_a_block_has_moved(self) -> None:
        """Moving what was drawn keeps how much is drawn, but the lowering
        read where it stood: a block placed in the cell, moved after the
        snapshot."""
        layout = _two(units.um(1), self.pdk)
        x1 = layout.cell.place(
            "X1",
            layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk),
        )
        snapshot = layout.snapshot()
        x1.move(0, 2000)
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            layout.apply(Routed(snapshot, ()))
        layout.apply(Routed(layout.snapshot(), ()))

    def test_apply_reads_the_snapshot_once(self) -> None:
        """`apply` reads its result's snapshot once, before any step, as
        base's did, every step reading that: a result whose snapshot gives
        another on a later read applies the first alone, which states none
        of the later's statements (Sol's review of !1275)."""
        layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        statement = least_spaces(layers="poly", why="a test of the reads")
        first = layout.snapshot()
        later = first.state(statement)

        class Reread:
            def __init__(self) -> None:
                self.routed = Routed(first, ())
                self.reads = 0

            @property
            def snapshot(self) -> object:
                self.reads += 1
                return first if self.reads == 1 else later

            def __getattr__(self, name: str) -> object:
                return getattr(self.routed, name)

        given = Reread()
        layout.apply(cast(Any, given))
        self.assertEqual(given.reads, 1)
        self.assertNotIn(statement, layout._stated)
        self.assertEqual(layout.tech.least_rows, set())

    def test_apply_writes_each_shape_as_ledares(self) -> None:
        """Each shape that a lowering drew written whole as Ledare's,
        whatever it held of its source, its relaxed strip and its scope, and
        each pin of no scope, as the crate's `Geometry` writes them
        (draw/apply_tests.rs); a shape on a layer that the PDK hasn't, or of
        a net that the schematic hasn't, refused in `generated_problem`'s
        words, those before it written and none after it, nor any pin, as
        the crate's test leaves them (Sol's review of !1275)."""

        def given(layer: str, x0: int, net: str) -> Shape:
            return Shape(
                layer, Rect(x0, 0, x0 + 100, 100), net, cell_pb2.Shape.BLOCK, True, "X9"
            )

        def written(layer: str, x0: int, net: str) -> tuple[object, ...]:
            return (
                layer,
                Rect(x0, 0, x0 + 100, 100),
                net,
                cell_pb2.Shape.GENERATED,
                False,
                "",
            )

        def fields(shape: Shape) -> tuple[object, ...]:
            return (
                shape.layer,
                shape.rect,
                shape.net,
                shape.source,
                shape.relaxed_strip,
                shape.scope,
            )

        layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        layout.apply(
            Routed(
                layout.snapshot(),
                (given("m2", 2000, "d"), given("via1", 2000, "d")),
                pins=(("d", given("m2", 2000, "d")),),
            )
        )
        self.assertEqual(
            [fields(s) for s in layout.cell.shapes],
            [written("m2", 2000, "d"), written("via1", 2000, "d")],
        )
        self.assertEqual(
            [(p.net, p.layer, p.rect, p.scope) for p in layout.cell.pins],
            [("d", "m2", Rect(2000, 0, 2100, 100), "")],
        )
        name = layout.schematic.name
        for bad, words in (
            (given("m9", 3000, "d"), f"{self.pdk.name} has no layer 'm9'"),
            (given("m1", 3000, "zz"), f"{name} has no net 'zz'"),
        ):
            layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
            with self.subTest(words=words), self.assertRaises(LayoutError) as raised:
                layout.apply(
                    Routed(
                        layout.snapshot(),
                        (given("m2", 2000, "d"), bad, given("m3", 4000, "d")),
                        pins=(("d", given("m2", 2000, "d")),),
                    )
                )
            self.assertEqual(str(raised.exception), words)
            self.assertEqual(
                [fields(s) for s in layout.cell.shapes], [written("m2", 2000, "d")]
            )
            self.assertEqual(list(layout.cell.pins), [])
            self.assertEqual(layout._lowerings, 0)

    def test_a_transaction_copies_an_origin_that_a_field_holds(self) -> None:
        """An origin that a field of the layout holds, a fill reason's here,
        through the public API: the transaction opens, as on base, which
        raised at the copy before `_core.Origin` copied itself (the
        re-check of !1275); the fork's copy holds the fork's objects and
        compares as base's did: against the original's state, the same
        until the original draws, whatever the fork draws; against the
        fork's own, never, the fork's identity its own."""

        class Reason(str):
            origin: Any = None

        layout = Layout(chain(NoParameters(), self.pdk), self.pdk)
        why = Reason("keep the fill away from the inverter")
        why.origin = layout.snapshot().origin
        layout.exclude_fill("X1", why=why)
        with layout.transaction() as drawing:
            mine = cast(Any, drawing._fill_exclusions[0].why).origin
            self.assertIsNot(mine, why.origin)
            self.assertTrue(mine.matches(layout._origin()))
            self.assertFalse(mine.matches(drawing._origin()))
            drawing.cell.add("m2", Rect(0, 0, 500, 500), "a", cell_pb2.Shape.BLOCK)
            self.assertTrue(mine.matches(layout._origin()))
            layout.cell.add("m2", Rect(0, 0, 500, 500), "a", cell_pb2.Shape.BLOCK)
            self.assertFalse(mine.matches(layout._origin()))

    def test_a_statement_that_holds_an_origin_is_forked(self) -> None:
        """A statement that holds an origin, through a fork: the fork's copy
        of the statement holds a copy of the origin, which holds the fork's
        copies of the statements that it read."""
        layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        layout._draw.set([statements.Cleared(("first",))])
        held = layout._origin()
        layout._draw.set([*layout._stated, statements.Cleared(cast(Any, (held,)))])
        fork = layout._fork()
        first, holding = fork._stated
        copied = cast(Any, holding).rows[0]
        self.assertIsNot(copied, held)
        self.assertIsNot(first, layout._stated[0])
        self.assertTrue(any(o is first for o in gc.get_referents(copied)))
        self.assertFalse(any(o is layout._stated[0] for o in gc.get_referents(copied)))

    @staticmethod
    def _ported(pdk: pdk_lib.Pdk) -> Layout:
        """A layout of a block of one port, `a`, and nothing else."""
        return Layout(
            Block(
                circuit_pb2.Package(
                    top="sample",
                    modules=[
                        circuit_pb2.Module(
                            name="sample", ports=[circuit_pb2.Port(name="a")]
                        )
                    ],
                )
            ),
            pdk,
        )

    def test_a_problem_of_a_lone_surrogate_is_refused_in_its_words(self) -> None:
        """A pin on a layer named with a lone surrogate, on no shape: its
        problem's words reach the refusal as Python's f-string made them,
        the LayoutError base raised, where the order's crate read the text
        as a str of Unicode and raised UnicodeEncodeError (Sol's review of
        !1286)."""
        layout = self._ported(pdk_lib.load("sky130A"))
        rect = Rect(0, 0, 100, 100)
        layout.cell.pin("a", "m1\ud800", rect)
        with self.assertRaises(LayoutError) as raised:
            layout.finish()
        words = str(raised.exception)
        self.assertTrue(words.startswith(f"{layout.schematic.name}:\n  "), words)
        self.assertIn(f"pin a at m1\ud800 {rect} is not on a shape of its net", words)

    def test_each_pin_off_its_nets_metal_in_the_pins_order(self) -> None:
        """Each pin's problem in the pins' order, a pin covered by its net's
        shapes on its layer alone, whole across several of them; a shape of
        another net or layer covers none (the check groups the shapes by
        layer and net once, Sol's review of !1286)."""
        layout = self._ported(pdk_lib.load("sky130A"))
        cell = layout.cell
        cell.add("m1", Rect(0, 0, 100, 100), "a")
        cell.add("m2", Rect(1000, 0, 1100, 100), "a")
        cell.add("m1", Rect(2000, 0, 2050, 100), "a")
        cell.add("m1", Rect(2050, 0, 2100, 100), "a")
        cell.add("m1", Rect(3000, 0, 3100, 100), "b")
        pins = [
            ("a", "m1", Rect(3000, 0, 3100, 100)),
            ("a", "m1", Rect(0, 0, 100, 100)),
            ("a", "m1", Rect(1000, 0, 1100, 100)),
            ("a", "m1", Rect(2000, 0, 2100, 100)),
            ("a", "m2", Rect(0, 0, 100, 100)),
        ]
        for net, layer, rect in pins:
            cell.pin(net, layer, rect)
        from ledare.layout import layout as layout_module

        found = layout_module._Finishing(layout).pins_on_metal()
        self.assertEqual(
            found,
            [
                f"pin {net} at {layer} {rect} is not on a shape of its net"
                for net, layer, rect in (pins[0], pins[2], pins[4])
            ],
        )

    def test_the_pins_cover_reads_its_neighbours_as_its_whole_group(self) -> None:
        """The pins' cover, its group of each pin indexed once, finds what a
        scan of the whole group in the cell's order finds, on seeded cells of
        two layers and two nets: shapes that overlap, touch, cover a pin in
        parts or span many of the index's squares, and pins on their metal,
        off it, or over another net's or layer's alone."""
        from ledare.layout import layout as layout_module

        def scanned(shapes: list[Shape], pins: list[Pin]) -> list[str]:
            return [
                f"pin {pin.net} at {pin.layer} {pin.rect} is not on a shape of its net"
                for pin in pins
                if not covered(
                    pin.rect,
                    [
                        s.rect
                        for s in shapes
                        if (s.layer, s.net) == (pin.layer, pin.net)
                        and s.rect.overlaps(pin.rect)
                    ],
                )
            ]

        for seed in range(40):
            rng = random.Random(seed)

            def rect(span: int) -> Rect:
                x, y = rng.randrange(0, 20_000, 5), rng.randrange(0, 20_000, 5)
                return Rect(
                    x, y, x + rng.randrange(5, span, 5), y + rng.randrange(5, span, 5)
                )

            shapes = [
                Shape(rng.choice(("m1", "m2")), rect(3000), rng.choice(("a", "b")))
                for _ in range(rng.randrange(1, 300))
            ]
            shapes += [Shape("m1", rect(60_000), "a") for _ in range(rng.randrange(3))]
            pins = [
                Pin(s.net, s.layer, s.rect)
                for s in rng.sample(shapes, min(len(shapes), 40))
            ] + [
                Pin(rng.choice(("a", "b")), rng.choice(("m1", "m2")), rect(2000))
                for _ in range(rng.randrange(1, 100))
            ]
            with self.subTest(seed=seed):
                found = layout_module._pins_off_metal(shapes, pins)
                self.assertEqual(found, scanned(shapes, pins))
                self.assertLess(len(found), len(pins))

    def test_the_pins_cover_of_an_indexed_group_reads_no_name(self) -> None:
        """A group that enough pins read to be indexed gives the scan's
        diagnostics where its names hold a lone surrogate, which the index
        never reads, as it holds the rectangles alone (!1479's review).
        Python's `Rect` refuses an inverted rectangle, which the drawing
        program's test holds instead."""
        from ledare.layout import layout as layout_module

        many = layout_module._INDEXED
        layer = "m1\ud800"
        off = Rect(0, 0, 100, 100)
        found = layout_module._pins_off_metal(
            [Shape(layer, Rect(100, 0, 200, 100), "a")], [Pin("a", layer, off)] * many
        )
        self.assertEqual(
            found, [f"pin a at {layer} {off} is not on a shape of its net"] * many
        )

    def test_a_group_that_few_pins_read_builds_no_index(self) -> None:
        """A group that fewer than `_INDEXED` pins read is scanned, its
        index never built, as an index of a few vast shapes fills many
        squares for one lookup (!1479's review: eight shapes 500 um square
        and one pin)."""
        from unittest import mock

        from ledare.layout import layout as layout_module

        vast = [Shape("m1", Rect(i, 0, i + 499_995, 499_995), "a") for i in range(8)]
        pins = [Pin("a", "m1", Rect(0, 0, 100, 100))] * (layout_module._INDEXED - 1)
        with mock.patch.object(
            layout_module._core, "RelaxedNear", side_effect=AssertionError
        ):
            self.assertEqual(layout_module._pins_off_metal(vast, pins), [])

    def test_apply_takes_a_result_of_its_own_layout_alone(self) -> None:
        """Two layouts of the same block, as yet without rows, so that every
        count agrees: each refuses what was drawn on a snapshot of the
        other."""
        mine = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        other = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        snapshot = other.snapshot()
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            mine.apply(Routed(snapshot, ()))
        other.apply(Routed(snapshot, ()))

    def test_apply_takes_its_own_result_after_many_layouts(self) -> None:
        """The layout's identity is a number of its state's, compared by
        value: after 300 states made, past the ints that Python keeps one of
        each, a layout still takes what was drawn on its own snapshot, and
        refuses another's."""
        made = [_core.DrawState() for _ in range(300)]
        self.assertGreater(made[-1].identity(), 256)
        mine = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        other = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        mine.apply(Routed(mine.snapshot(), ()))
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            mine.apply(Routed(other.snapshot(), ()))

    def test_a_snapshot_keeps_the_layouts_options_as_they_stood(self) -> None:
        """The rows' least figures (`least_spaces`), the layout's own option,
        stated after a snapshot, don't change it or the placement it makes,
        whose rules share the PDK's caches; stated on the snapshot, they
        change neither the layout nor the snapshot before, until applied."""
        statement = least_spaces(layers="poly", why="a test of the options")
        snapshot = self.layout.snapshot()
        self.layout.state(statement)
        self.assertEqual(self.layout.tech.least_rows, {"poly"})
        self.assertEqual(snapshot.tech.least_rows, set())
        self.assertIs(snapshot.again.tech, snapshot.tech)
        layout = Layout(nfet(NoParameters(), self.pdk), self.pdk)
        before = layout.snapshot()
        staged = before.state(statement)
        self.assertEqual(staged.tech.least_rows, {"poly"})
        self.assertIs(staged.again.tech, staged.tech)
        self.assertEqual(
            (before.tech.least_rows, layout.tech.least_rows), (set(), set())
        )
        self.assertNotIn(statement, layout._stated)
        layout.apply(Routed(staged, ()))
        self.assertEqual(layout.tech.least_rows, {"poly"})
        self.assertIn(statement, layout._stated)

    def test_native_geometry_errors_use_the_layout_error_contract(self) -> None:
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1", core.nmos(w=220, l=core.min_length_nm), d="d", g="g", s="s", b="s"
        )
        block = netlist.build("narrow", [inout("d"), inp("g"), ground("s")])
        target = Layout(block, self.pdk)
        with self.assertRaisesRegex(
            LayoutError, "^narrow.*: fingers 220 nm wide are too narrow"
        ):
            target.place_rows(*self.rows)
        self.assertFalse(target.cell.shapes)
        self.assertFalse(target.drawn)

    def test_failed_placement_can_be_corrected(self) -> None:
        with self.assertRaisesRegex(LayoutError, "requires sd"):
            self.layout.place_rows(
                dataclasses.replace(self.rows[0], sd=None), self.rows[1]
            )
        self.assertFalse(self.layout.cell.shapes)
        self.assertFalse(self.layout.drawn)
        self.layout.place_rows(*self.rows)

    def test_one_rows_placement_per_cell_in_either_api(self) -> None:
        for first in ("place_rows", "place_frames"):
            for second in ("place_rows", "place_frames"):
                with self.subTest(first=first, second=second):
                    target = Layout(inverter(units.um(1), self.pdk), self.pdk)
                    self._place(target, first)
                    with self.assertRaisesRegex(
                        LayoutError,
                        f"^{target.schematic.name}: place_rows and place_frames "
                        "draw one set of rows per cell$",
                    ):
                        self._place(target, second)

    def test_only_row_declarations_are_placed(self) -> None:
        """A row string, which states neither the row's name nor its
        turning, is refused rather than placed as a guess."""
        with self.assertRaisesRegex(LayoutError, "only named row"):
            self.layout.place_rows(cast(Any, "M1"), self.rows[1])
        self.assertFalse(self.layout.cell.shapes)

    def test_block_code_names_the_rows_vocabulary_from_the_layout_module(
        self,
    ) -> None:
        """Block code may import only the layout module of the layout
        packages (and the routing package), which re-exports what a block
        declares rows with and reads of their placement."""
        from ledare.layout import layout as layout_module
        from ledare.layout.rows import declarations as declarations_module
        from ledare.layout.rows import native as native_module

        for module, names in (
            (
                declarations_module,
                "CellRow DeclarationError Sd Taps Transistors row tap",
            ),
            (
                native_module,
                "Align AtLeast Capacitors Frame Gap Native NativeContact "
                "NativeFrame NativeRow NativeRows Resistors at_least auto "
                "capacitors frame resistors",
            ),
        ):
            for name in names.split():
                with self.subTest(name):
                    self.assertIn(name, layout_module.__all__)
                    self.assertIs(getattr(layout_module, name), getattr(module, name))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
