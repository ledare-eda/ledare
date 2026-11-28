"""Tests `Layout`, which the drawing steps draw with, without DRC or LVS:
the schematic's pairs checked against rows placed as the drawing step
places a diagram's, what `finish` checks, shapes, passive devices, blocks
of blocks, and the native rows themselves. A finished cell of
transistors is an inverter drawn as `inverter_case.draw_inverter` draws it:
its rows a stick diagram of rows alone (testdata/inverter_rows.stk), routed
from its graph kept as text. The shapes and pins that `finish`'s checks are
held to, which stand exactly where a test puts them, are written into the
cells directly, a wire's and a via's as routing's."""

from __future__ import annotations

import collections
import dataclasses
import gc
import inspect
import itertools
import random
import re
import sys
import unittest
from pathlib import Path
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
from ledare.layout.cell import (
    GapsAlikeStatement,
    NamedCut,
    RelaxationStatement,
    SingleCutsStatement,
)
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.choices import Choices, OrderTaken, RoomTaken, RoomVia
from ledare.layout.devices import primitives
from ledare.layout.geometry import covered
from ledare.layout.golden import golden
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
    allow_unrelated_conductors,
    frame,
    least_enclosures,
    least_end_caps,
    least_spaces,
    least_widths,
    no_end_pads,
    no_matched_enclosures,
    no_notch_fill,
    parameters_no_matched_enclosures,
    parameters_pins_field,
    parameters_single_cuts,
    resistors,
    row,
    same_metal,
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
from ledare.layout.rows import inputs, testing
from ledare.layout.rows.declarations import RowsError
from ledare.layout.rows.matched_cuts_testing import unheld
from ledare.layout.rows.taps import taps as distance
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.parameters_pb2 import NoParameters
from ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.intents import (
    Mirrored,
    ParasiticSymmetry,
    Symmetric,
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
    out,
    supply,
)

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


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


# The inverter's graph (`inverter_case.ROUTING`), with the gate of the
# NMOS's dummy at its drain's end, which is on vss, the NMOS's bulk, routed
# on m2 to vss's strap (testdata/inverter_dummy_gate.txtpb).
_DUMMY_GATE = Path(__file__).parent / "testdata" / "inverter_dummy_gate.txtpb"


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


def _routed(
    layout: Layout, diagram: str, graph: Path = inverter_case.ROUTING
) -> NativeRows:
    """The inverter's rows, from the top vdd's tap, the PMOS, the NMOS and
    vss's tap, a stick diagram of rows alone, `diagram`, one of the test's
    arguments, placed as the drawing step places them (`case_drawing.rows`),
    and routed from `graph`, a graph kept as text, which names the rows and
    not their devices; unfinished."""
    native = case_drawing.rows(layout, diagram)
    graph_texts.drawn(layout, graph)
    return native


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


def other_inverter_layout(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """Another layout of `inverter`, with the PMOS a micron below its tap
    (testdata/inverter_spaced.stk), leaving m3 and m4 open to its parent's
    connect, as `inverter_layout` does; finished."""
    layout = Layout(inverter(p, pdk), pdk)
    layout.leave_open("m3", "m4", why="its parent joins its pins from m4, over it")
    _routed(layout, "inverter_spaced.stk")
    return layout.finish()


@schematic_script(parameters=Stated)
def stated_inverter(p: Stated, pdk: pdk_lib.Pdk) -> str:
    """The inverter at `p.w`, whose parameters state single cuts too."""
    return _inverter_script(p.w, pdk)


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


# An n-well beside the inverter, far to the right of its rows, which no tap
# of the inverter's ties.
_UNTIED_WELL = Rect(50_000, 0, 52_000, 2_000)


def untied_well_inverter_layout(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The inverter's picture and `_UNTIED_WELL`, on no net; finished."""
    layout = Layout(inverter(p, pdk), pdk)
    _drawn_inverter(layout)
    _add(layout, "nwell", _UNTIED_WELL)
    return layout.finish()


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


def _two_cell(
    p: units_pb2.Length,
    pdk: pdk_lib.Pdk,
    second: _Drawing = inverter_layout,
) -> Cell:
    """`two`'s cell at `p`, its inverters' cells given, X2's drawn by
    `second`, placed and joined (`_place_two`); finished."""
    drawing = Layout(two(p, pdk), pdk, _two_children(p, pdk, second))
    _place_two(drawing)
    return drawing.finish()


@schematic_script
def stubbed(p: NoParameters, pdk: pdk_lib.Pdk) -> str:
    """The inverter, 1 um wide, with a port p that reaches none of its
    devices."""
    del p
    return _inverter_script(units.um(1), pdk, ', inout("p", no_connect = True)')


def stubbed_layout(p: NoParameters, pdk: pdk_lib.Pdk) -> Cell:
    """The inverter, and p's pin on a stub of m2 of its own, right of it;
    finished."""
    layout = Layout(stubbed(p, pdk), pdk)
    _drawn_inverter(layout)
    stub = Rect(layout.cell.bbox.x1 + 2000, 0, layout.cell.bbox.x1 + 3000, 1000)
    _add(layout, "m2", stub, "p")
    _pin(layout, "p", "m2", stub)
    return layout.finish()


# The stubbed inverter, its p on n, which nothing else is on.
stub_holder = schematic_script(
    "stub_holder",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stubbed"), a = "a", y = "y", vdd = "vdd", vss = "vss", p = no_connect("n"))
    """,
    children={"stubbed": stubbed},
    module=__name__,
)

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


def _resistors(pdk: pdk_lib.Pdk, *bodies: str) -> Block:
    """A resistor R<k> from a<k> to b<k> for each of `bodies`, its body net."""
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    ports = [ground("vss")]
    for k, body in enumerate(bodies):
        netlist.add(f"R{k}", resistor, a=f"a{k}", b=f"b{k}", body=body)
        ports += [inout(f"a{k}"), inout(f"b{k}")]
    ports += [inout(body) for body in sorted(set(bodies) - {"vss"})]
    return netlist.build("resistors", ports)


def _handmade_inverter(pdk: pdk_lib.Pdk) -> Block:
    """An inverter that no generator made."""
    core = pdk.device_class("core")
    w, length = units.length_nm(units.um(1)), core.min_length_nm
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=2 * w, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=length), d="y", g="a", s="vss", b="vss")
    return netlist.build("inverter", _PORTS)


def _resistor_loaded(pdk: pdk_lib.Pdk, mirrored_bias: bool) -> Block:
    """A differential pair M1, M2 with resistor loads R1, R2, which the
    rows don't draw, and no symmetric pairs declared; its tail is M0,
    or, if `mirrored_bias`, M6 of a current mirror with its diode M5, a
    mirrored pair."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    if mirrored_bias:
        netlist.add("M5", nmos, d="bias", g="bias", s="vss", b="vss")
        netlist.add("M6", nmos, d="t", g="bias", s="vss", b="vss")
    else:
        netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored_bias:
        netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("loaded", [*ports, supply("vdd"), ground("vss")])


def _cascoded(pdk: pdk_lib.Pdk, mirrored: bool) -> Block:
    """A differential pair M1, M2 on tail M0, with cascodes M3, M4 and
    resistor loads R1, R2, and no symmetric pairs declared; M1 and M2 a
    mirrored pair if `mirrored`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="a", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="b", g="inn", s="t", b="vss")
    netlist.add("M3", nmos, d="x", g="bias", s="a", b="vss")
    netlist.add("M4", nmos, d="y", g="bias", s="b", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("cascoded", [*ports, supply("vdd"), ground("vss")])


def _differential(
    pdk: pdk_lib.Pdk,
    load: bool,
    pairs: bool,
    mirrored: bool = False,
    grouped: bool = False,
) -> Block:
    """A differential pair M1, M2 on tail M0, declared a symmetric pair if
    `pairs`; with a current mirror load M3, M4 if `load`, which makes the
    circuit asymmetric (M3 is its diode), and with the pair and the load
    declared mirrored pairs if `mirrored`, or match groups of two if
    `grouped`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    if load:
        netlist.add("M3", nmos, d="x", g="x", s="vss", b="vss")
        netlist.add("M4", nmos, d="y", g="x", s="vss", b="vss")
    if pairs:
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
    if grouped:
        netlist.add_intents(
            *precise_match(
                (
                    "M1",
                    "M2",
                )
            )
        )
        netlist.add_intents(
            *moderate_match(
                (
                    "M3",
                    "M4",
                )
            )
        )
    ports = [inp("inp"), inp("inn"), inp("bias"), out("y"), ground("vss")]
    return netlist.build("differential", ports + ([] if load else [out("x")]))


def _placed(block: Block, pdk: pdk_lib.Pdk, picture: str) -> None:
    """`block`'s rows of `picture`, each turned up, named after its line
    ("line1"), placed as the drawing step places a diagram's rows: the
    picture written as a stick diagram of rows alone (`case_drawing.picture`,
    `case_drawing.rows`), whose refusals name its lines."""
    case_drawing.rows(
        Layout(block, pdk), "pairs.stk", text=case_drawing.picture(picture, sd="up")
    )


class PairsTest(unittest.TestCase):
    """Rows with an axis mirror the schematic's symmetric and mirrored
    pairs, and the schematic declares the pairs that they mirror; a
    problem of a row names its source and its declaration."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def _place(
        self,
        picture: str,
        load: bool = False,
        pairs: bool = True,
        mirrored: bool = False,
    ) -> None:
        """Places the rows of `picture`, each turned up, named after its
        line ("line1"), as a stick diagram of rows alone placed as the
        drawing step places it (`_placed`)."""
        _placed(_differential(self.pdk, load, pairs, mirrored), self.pdk, picture)

    def _fails(self, message: str, picture: str, **kwargs: bool) -> None:
        """A refusal of `message`, "line N: <row>: <problem>", the row as
        declared and the problem, at the diagram's line of the row, the
        picture's line N: `case_drawing.picture` writes the rows one a line
        from the diagram's line 9, so a picture of no blank or comment
        line holds its line N's row at the diagram's line 8 + N."""
        number, _, declared = message.partition(": ")
        line = 8 + int(number.removeprefix("line "))
        with self.assertRaisesRegex(
            LayoutError, rf"pairs\.stk:{line}: " + re.escape(declared)
        ):
            self._place(picture, **kwargs)

    def test_pairs_mirrored(self) -> None:
        self._place("M1 | M2\nM0 | M0\ntap vss")

    def test_rows_without_an_axis_are_not_checked(self) -> None:
        """Such as a common centroid row."""
        self._place("M1 M2 M2 M1\nM0\ntap vss")

    def test_a_pair_must_be_mirrored(self) -> None:
        self._fails(
            'line 1: row("M1 M2", sd="up", name="line1"): the schematic pairs M1 '
            "with M2, but M1 is in no row with an axis",
            "M1 M2\nM0 | M0\ntap vss",
        )

    def test_a_paired_device_is_not_on_the_axis(self) -> None:
        self._fails(
            'line 1: row("M1 M2 | M2 M1", sd="up", name="line1"): M1 is on the '
            "axis, but the schematic pairs it with M2",
            "M1 M2 | M2 M1\nM0 | M0\ntap vss",
        )

    def test_a_paired_device_is_mirrored_to_its_pair(self) -> None:
        self._fails(
            'line 1: row("M1 | M0", sd="up", name="line1"): M1 is mirrored to M0, '
            "but the schematic pairs it with M2",
            "M1 | M0\nM2\ntap vss",
        )

    def test_a_problem_names_the_source_and_declaration_of_its_row(self) -> None:
        """The line of code that declared the row, then the row as it was
        declared; and nothing is drawn."""
        block = _differential(self.pdk, load=False, pairs=True)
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

    def test_a_problem_names_the_line_of_its_row(self) -> None:
        """Of the row that the device is first in, at the diagram's line of
        that row, which isn't the first row's; each row named after its
        picture's line, which a blank line or a comment above puts on a line
        other than its index among the rows plus one. The diagram that
        `case_drawing.picture` writes holds its rows from its line 9, one a
        line."""
        cases = {
            "tap vss\n\nM1 M2\nM0 | M0": (
                'pairs.stk:10: row("M1 M2", sd="up", name="line3"): the schematic '
                "pairs M1 with M2, but M1 is in no row with an axis; pairs.stk:10: "
                'row("M1 M2", sd="up", name="line3"): the schematic pairs M2 with '
                "M1, but M2 is in no row with an axis"
            ),
            "# the tail\nM0 | M0\n\nM1 M2 | M2 M1\ntap vss": (
                'pairs.stk:10: row("M1 M2 | M2 M1", sd="up", name="line4"): M1 is '
                "on the axis, but the schematic pairs it with M2; pairs.stk:10: "
                'row("M1 M2 | M2 M1", sd="up", name="line4"): M2 is on the axis, '
                "but the schematic pairs it with M1"
            ),
            "tap vss\n# M1 mirrored to the tail\nM1 | M0\nM2": (
                'pairs.stk:10: row("M1 | M0", sd="up", name="line3"): M1 is mirrored '
                "to M0, but the schematic pairs it with M2; pairs.stk:11: "
                'row("M2", sd="up", name="line4"): the schematic pairs M2 with M1, '
                "but M2 is in no row with an axis"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                with self.assertRaisesRegex(LayoutError, f": {re.escape(message)}$"):
                    self._place(picture)

    def test_a_symmetry_must_be_declared(self) -> None:
        with self.assertRaisesRegex(
            LayoutError,
            r": the rows mirror \(M1, M2\), which is a symmetry of the circuit: "
            "declare them as symmetric pairs in the schematic; add "
            r"ParasiticSymmetry\(\) to require equal parasitics$",
        ):
            self._place("M1 | M2\nM0 | M0\ntap vss", pairs=False)

    def test_a_symmetry_with_parts_drawn_elsewhere(self) -> None:
        """The loads aren't in the rows, but the pair's mirror image needs
        them paired too."""
        block = _resistor_loaded(self.pdk, mirrored_bias=False)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            "symmetry of the circuit: declare them",
        ):
            _placed(block, self.pdk, "M1 | M2\nM0 | M0\ntap vss")

    def test_a_symmetry_beside_a_pair_mirrored_for_matching(self) -> None:
        """The bias's current mirror is mirrored only to match it, which
        doesn't make the differential pair any less a symmetry."""
        block = _resistor_loaded(self.pdk, mirrored_bias=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            r"symmetry of the circuit: declare them as symmetric pairs in the "
            r"schematic; add ParasiticSymmetry\(\) to require equal parasitics$",
        ):
            _placed(block, self.pdk, "M1 | M2\nM5 | M6\ntap vss")

    def test_a_mirrored_pair_that_is_a_symmetry(self) -> None:
        """A pair declared mirrored, but which is a symmetry with the
        cascodes that the rows mirror and the loads drawn elsewhere,
        must be declared symmetric, so that validation checks it. (With the
        cascodes their own mirror images, validation finds no symmetry.)"""
        block = _cascoded(self.pdk, mirrored=True)
        with self.assertRaisesRegex(
            RowsError,
            r"^the rows mirror \(M1, M2\), \(M3, M4\), which with \(R1, R2\) "
            "is a symmetry of the circuit: declare them as symmetric pairs in "
            "the schematic, not as mirrored ones",
        ):
            inputs.check_pairs(
                block.package,
                block.module,
                testing.rows_of("M3 | M4\nM1 | M2\nM0 | M0\ntap vss"),
            )

    def test_rows_without_an_axis_are_their_own_mirror_images(self) -> None:
        """The cascodes' common centroid row isn't mirrored, so they are no
        pairs, and neither, then, are M1 and M2 a symmetric pair: the
        rows mirror them only to match them."""
        rows = testing.rows_of("M3 M4 M4 M3\nM1 | M2\nM0 | M0\ntap vss")
        mirrored = _cascoded(self.pdk, mirrored=True)
        inputs.check_pairs(mirrored.package, mirrored.module, rows)
        block = _cascoded(self.pdk, mirrored=False)
        with self.assertRaisesRegex(
            RowsError,
            r"^the rows mirror \(M1, M2\), which the schematic neither "
            "pairs nor mirrors",
        ):
            inputs.check_pairs(block.package, block.module, rows)

    def test_mirrored_for_matching_only(self) -> None:
        """A current mirror load makes the circuit asymmetric, so it can't
        declare symmetric pairs, but its layout still mirrors the load and
        the pair, to match them: they are mirrored pairs."""
        picture = "M3 | M4\nM1 | M2\nM0 | M0\ntap vss"
        self._place(picture, load=True, pairs=False, mirrored=True)

    def test_mirrored_pairs_are_declared(self) -> None:
        """Pairs that rows mirror but that are no symmetry must be declared
        mirrored, so that what can be checked of them is."""
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            self._place("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", load=True, pairs=False)

    def test_match_groups_are_no_mirrored_pairs(self) -> None:
        """A match group of two says only that its parts must be matched,
        however the layout arranges them, so rows that mirror them must
        still have them declared as mirrored pairs."""
        block = _differential(self.pdk, load=True, pairs=False, grouped=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            _placed(block, self.pdk, "M3 | M4\nM1 | M2\nM0 | M0\ntap vss")

    def test_a_mirrored_pair_must_be_mirrored(self) -> None:
        cases = {
            "M3 M4\nM1 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 M4", sd="up", name="line1"): the schematic '
                "mirrors M3 with M4, but M3 is in no row with an axis"
            ),
            "M3 M4 | M4 M3\nM1 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 M4 | M4 M3", sd="up", name="line1"): M3 is on the '
                "axis, but the schematic mirrors it with M4"
            ),
            "M3 | M1\nM4 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 | M1", sd="up", name="line1"): M1 is mirrored to '
                "M3, but the schematic mirrors it with M2"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                self._fails(message, picture, load=True, pairs=False, mirrored=True)


_WIDE_PORTS = [inout("p", no_connect=True), inout("q", no_connect=True)]

# A block of no devices whose layout draws its ports' metal: a side of
# `_WideCase`'s, the plate and its stub on p, or the island on q.
wide_child = schematic_script(
    "wide_child",
    """
    ports([inout("p", no_connect = True), inout("q", no_connect = True)])
    """,
    module=__name__,
)

# `wide_child` placed, its p and q the parent's.
wide_parent = schematic_script(
    "wide_parent",
    """
    ports([inout("p"), inout("q")])
    instance("X1", child("child"), p = "p", q = "q")
    """,
    children={"child": wide_child},
    module=__name__,
)


@dataclasses.dataclass(frozen=True)
class _WideCase:
    """A wide plate of p on `layer` with a 1 um stub of it, and q's island
    `gap` past the stub's end, as drc/sky130A/fixtures.py's `huge` draws
    them; and an extension of each, on its far side from the gap, where a
    parent pins a net whose metal a child draws."""

    layer: str
    plate: Rect
    stub: Rect
    island: Rect
    p_extension: Rect
    q_extension: Rect

    @staticmethod
    def on(pdk: str, gap: int) -> _WideCase:
        """gf180mcuD's m5, MT.2b: a 12 um plate, its stub 1 um past it.
        sky130A's m3, m3.3c: a 4 um plate, its stub 0.4 um past it, within
        HugeM's halo."""
        if pdk == "gf180mcuD":
            x = 13000 + gap
            return _WideCase(
                "m5",
                Rect(0, 0, 12000, 12000),
                Rect(12000, 5500, 13000, 6500),
                Rect(x, 5250, x + 600, 6750),
                Rect(-1000, 5500, 0, 6500),
                Rect(x + 600, 5250, x + 1600, 6750),
            )
        x = 400 + gap
        return _WideCase(
            "m3",
            Rect(-4000, -2000, 0, 2000),
            Rect(-500, -500, 400, 500),
            Rect(x, -500, x + 1000, 500),
            Rect(-5000, -500, -4000, 500),
            Rect(x + 1000, -500, x + 2000, 500),
        )

    def finish(self, pdk: pdk_lib.Pdk, owner: str) -> None:
        """`finish` the case, the plate and stub and the island all the
        cell's (`owner` "cell"); the island a child's, X1's (`"child
        island"`); or the plate and stub X1's (`"child plate"`), the other
        side the parent's, each level pinning each net on its own metal,
        the other net's far extension where it draws one side alone."""
        plated = [(self.plate, "p"), (self.stub, "p")]
        island = [(self.island, "q")]
        if owner == "cell":
            flat = Layout(Netlist().build("wide_stub", list(_WIDE_PORTS)), pdk)
            for rect, net in plated + island:
                _add(flat, self.layer, rect, net)
            _pin(flat, "p", self.layer, self.stub)
            _pin(flat, "q", self.layer, self.island)
            flat.finish()
            return
        # Each level draws one side of the gap and the other net's far
        # extension, which joins the other level's side, where it pins it.
        p_extension, q_extension = (self.p_extension, "p"), (self.q_extension, "q")
        if owner == "child island":
            inner, outer = [*island, p_extension], [*plated, q_extension]
        else:
            inner, outer = [*plated, q_extension], [*island, p_extension]

        def draw() -> Cell:
            """The child's side of the gap, finished."""
            child = Layout(wide_child(NoParameters(), pdk), pdk)
            child.leave_open(self.layer, why="the parent draws the other side")
            for rect, net in inner:
                _add(child, self.layer, rect, net)
            for net in ("p", "q"):
                rect = next(r for r, n in inner if n == net)
                _pin(child, net, self.layer, rect)
            return child.finish()

        cells = draw().library(pdk.name)
        given = ChildCell(
            wide_child, NoParameters(), cells, f"{draw.__name__}, drawn in this process"
        )
        block = wide_parent(NoParameters(), pdk)
        parent = Layout(block, pdk, ChildCells([given]))
        x1 = parent.cell.place(
            "X1", parent.children.cell("X1", parent.schematic.instance("X1"), pdk)
        )
        drawn = Rect.bounding([rect for rect, _ in inner])
        x1.move(drawn.x0 - x1.bbox.x0, drawn.y0 - x1.bbox.y0)
        for rect, net in outer:
            _add(parent, self.layer, rect, net)
        for net in ("p", "q"):
            rect = next(r for r, n in outer if n == net)
            _pin(parent, net, self.layer, rect)
        parent.finish()


class WideStubsTest(unittest.TestCase):
    """`finish` names a stub of a wide plate whose metal, as the decks hold
    it, stands nearer other metal than the wide space (`Layer.wide_stubs`):
    on gf180mcuD's m5 the whole stub (MT.2b), on sky130A's m3 its metal
    within 0.4 um of the plate (m3.3c); the plate and stub, or the island,
    drawn by a child that the cell places, which `finish` reads flattened
    with its own (a check of the cell's own shapes alone would pass the
    children's cases)."""

    def test_a_stub_nearer_than_the_wide_space_is_named_at_every_level(self) -> None:
        for pdk_name, refused, kept, stub, island in (
            (
                "gf180mcuD",
                520,
                600,
                "m5 (12, 5.5)-(13, 6.5) um (p)",
                "stands 0.520 um from m5 (13.52, 5.25)-(14.12, 6.75) um (q), under "
                "the wide metal's space, 0.6 um",
            ),
            (
                "sky130A",
                395,
                400,
                "m3 (-0.5, -0.5)-(0.4, 0.5) um (p)",
                "stands 0.395 um from m3 (0.795, -0.5)-(1.795, 0.5) um (q), under "
                "the wide metal's space, 0.4 um",
            ),
        ):
            pdk = pdk_lib.load(pdk_name)
            for owner in ("cell", "child island", "child plate"):
                with self.subTest(pdk=pdk_name, owner=owner):
                    _WideCase.on(pdk_name, kept).finish(pdk, owner)
                    with self.assertRaises(LayoutError) as raised:
                        _WideCase.on(pdk_name, refused).finish(pdk, owner)
                    self.assertIn(
                        f"{stub} is of a wide piece of p's merged metal",
                        str(raised.exception),
                    )
                    self.assertIn(island, str(raised.exception))

    def test_a_stub_past_the_halo_keeps_the_layers_space(self) -> None:
        """On sky130A, a stub 1 um long, whose end stands past HugeM's 0.4
        um halo, 0.395 um from q's island: the deck finds nothing (its
        fixture's `stub=1`), nor does `finish`."""
        case = _WideCase.on("sky130A", 395)
        far = dataclasses.replace(
            case,
            stub=Rect(-500, -500, 1000, 500),
            island=Rect(1395, -500, 2395, 500),
            q_extension=Rect(2395, -500, 3395, 500),
        )
        far.finish(pdk_lib.load("sky130A"), "cell")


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
    """What `finish` checks, each on a layout that is wrong in one way."""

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

    def test_a_finished_cell(self) -> None:
        """Named after the schematic's module, frozen, with pins of its
        ports, on each PDK."""
        for name in testing.PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                cell = inverter_layout(units.um(1), pdk)
                self.assertEqual(cell.name, inverter(units.um(1), pdk).name)
                self.assertTrue(cell.frozen)
                self.assertEqual(
                    sorted({pin.net for pin in cell.pins}), ["a", "vdd", "vss", "y"]
                )
                self.assertEqual(cell.instances, [])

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

    def test_every_device_and_port(self) -> None:
        case_drawing.rows(
            self.layout, "nmos.stk", text=case_drawing.picture("MN\ntap vss", sd="down")
        )
        text = self._fails(
            "port a, y, vdd, vss has no pin",
            "MP has 1 fingers in the schematic but 0 in the layout",
        )
        # The block's name first, and the rows' description last.
        self.assertTrue(text.startswith(f"{self.layout.schematic.name}:\n  "), text)
        self.assertTrue(text.endswith(f"\n\nRows:\n{self.layout.describe()}"), text)

    def test_dummies_are_reported_in_the_cell(self) -> None:
        """The rows' dummies, as `dummies` gives them, each named in the
        cell by a number that the module's devices and instances don't
        have as a name, here dummy1 and dummy3, an inverter's PMOS and
        NMOS; a block without them reports none. The NMOS's row ends on
        its bulk (its source, vss) and on y."""
        netlist = Netlist()
        core = self.pdk.device_class("core")
        l = core.min_length_nm
        netlist.add("dummy1", core.pmos(w=2000, l=l), d="y", g="a", s="vdd", b="vdd")
        netlist.add("dummy3", core.nmos(w=1000, l=l), d="y", g="a", s="vss", b="vss")
        layout = Layout(netlist.build("named", _PORTS), self.pdk)
        _routed(layout, "finish_dummies.stk", _DUMMY_GATE)
        self.assertEqual(
            sorted((m.d, m.g, m.s, m.fingers) for m in layout.dummies),
            [("vss", "vss", "vss", 1), ("y", "vss", "y", 1)],
        )
        cell = layout.finish()
        self.assertEqual([d.name for d in cell.dummies], ["dummy2", "dummy4"])
        self.assertEqual([d.mosfet for d in cell.dummies], layout.dummies)
        _drawn_inverter(self.layout)
        self.assertFalse(self.layout.finish().dummies)

    def test_each_n_well_carries_the_net_of_its_taps(self) -> None:
        """`finish` gives each n-well the net of the taps in it, as its check
        of shorts through a well ties them (`connectivity.well_nets`): the
        inverter's PMOS's well, which vdd's tap ties, in the cell and its
        library alike."""
        _drawn_inverter(self.layout)
        cell = self.layout.finish()
        wells = [s for s in cell.shapes if s.layer == "nwell"]
        self.assertTrue(wells)
        self.assertEqual({s.net for s in wells}, {"vdd"})
        (top,) = cell.library("gf180mcuD").cells
        self.assertEqual(
            {s.net for s in top.geometry.shapes if s.layer == "nwell"}, {"vdd"}
        )

    def test_a_well_that_no_tap_ties_carries_no_net(self) -> None:
        """An n-well that no tap ties carries no net after `finish`, though
        its drawing named vdd's, so that no net stands in for its missing
        tap; the inverter's own well keeps vdd's, which its tap ties."""
        _drawn_inverter(self.layout)
        _add(self.layout, "nwell", _UNTIED_WELL, "vdd")
        cell = self.layout.finish()
        self.assertEqual(
            {
                (s.rect == _UNTIED_WELL, s.net)
                for s in cell.shapes
                if s.layer == "nwell"
            },
            {(False, "vdd"), (True, "")},
        )

    def test_a_placed_blocks_well_that_only_the_cell_ties_is_refused(self) -> None:
        """A placed block's n-well carries the net of the taps that its own
        layout draws, as its cell is data that no parent changes: `finish`
        refuses a cell whose own n-tap alone ties one, here X2's well that
        no tap of the inverter's ties, which would reach the checks on no
        net."""
        # X2 2 um wide, so that its cell is the only one of the inverter at
        # its parameters.
        layout = _two(units.um(2), self.pdk, second=untied_well_inverter_layout)
        _place_two(layout)
        (x2,) = [i for i in layout.cell.instances if i.name == "X2"]
        well = x2.transform.rect(_UNTIED_WELL)
        tap = Rect(well.x0 + 500, well.y0 + 500, well.x0 + 1000, well.y0 + 1000)
        _add(layout, "tap", tap, "vdd")
        _add(layout, "nplus", tap.grown(200))
        with self.assertRaisesRegex(
            LayoutError,
            r"X2's n-well at .* is tied to vdd by taps outside its block alone: a "
            r"placed block ties its n-wells with taps of its own",
        ):
            layout.finish()

    def test_the_abutting_edges_are_recorded_in_the_cell(self) -> None:
        """The edges where the block states that its cell abuts
        (`abut`) are the cell's, in its library too, where a parent reads
        them; a block that states none records none."""
        _drawn_inverter(self.layout)
        self.assertFalse(self.layout.finish().abutting)
        layout = Layout(inverter(units.um(1), self.pdk), self.pdk)
        layout.abut("bottom", "top")
        _drawn_inverter(layout)
        cell = layout.finish()
        self.assertEqual(cell.abutting, {"top", "bottom"})
        top = cell.library("gf180mcuD").cells[0]
        self.assertEqual(
            list(top.geometry.abutting),
            [circuit_pb2.Port.TOP, circuit_pb2.Port.BOTTOM],
        )

    def test_short(self) -> None:
        _drawn_inverter(self.layout)
        _add(self.layout, "m2", Rect(100_000, 0, 101_000, 1000), "a")
        _add(self.layout, "m2", Rect(101_000, 0, 102_000, 1000), "y")
        self._fails(
            re.escape(
                "a and y are shorted: m2 (100, 0)-(101, 1) um (a) touches "
                "m2 (101, 0)-(102, 1) um (y)"
            ),
        )

    def test_open(self) -> None:
        _drawn_inverter(self.layout)
        _add(self.layout, "m1", Rect(100_000, 0, 101_000, 1000), "a")
        self._fails(
            re.escape("a is in 2 unconnected pieces, e.g. at "),
            re.escape("m1 (100, 0)-(101, 1) um"),
        )

    def test_floating(self) -> None:
        """A piece of a net that reaches no device's terminal and no pin
        floats, as open's stray m1 does; the rest of a reaches the gates."""
        _drawn_inverter(self.layout)
        _add(self.layout, "m1", Rect(100_000, 0, 101_000, 1000), "a")
        _add(self.layout, "via1", Rect(100_100, 100, 100_360, 360), "a")
        _add(self.layout, "m2", Rect(100_000, 0, 101_000, 3000), "a")
        text = self._fails(
            re.escape(
                "a piece of net a floats: 3 shapes on m1, m2 and via1 within "
                "(100, 0)-(101, 3) um, e.g. m1 (100, 0)-(101, 1) um, reach no "
                "gate, diffusion, tap, resistor head, capacitor plate or pin"
            )
        )
        self.assertEqual(text.count("floats"), 1, text)

    def test_a_childs_pin_ends_no_piece_in_its_parent(self) -> None:
        """X1's p is a stub with its pin, which its own finish passes, as
        the pin ends its piece; its parent ties p to n, which nothing else
        is on, so the stub floats there, and the problem names the pin."""
        block = stub_holder(NoParameters(), self.pdk)
        cells = stubbed_layout(NoParameters(), self.pdk).library(self.pdk.name)
        given = ChildCell(
            stubbed, NoParameters(), cells, "stubbed_layout, drawn in this process"
        )
        layout = Layout(block, self.pdk, ChildCells([given]))
        x1 = layout.cell.place(
            "X1",
            layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk),
        )
        for pin in x1.pins():
            if pin.net != "p":
                _add(layout, pin.layer, pin.rect, pin.net)
                _pin(layout, pin.net, pin.layer, pin.rect)
        (stub,) = x1.pins("p")
        with self.assertRaises(LayoutError) as caught:
            layout.finish()
        self.assertIn(
            f"a piece of net n floats: m2 {stub.rect} reaches no gate, "
            "diffusion, tap, resistor head, capacitor plate or pin; it holds "
            "X1's pin of p, which reaches nothing in X1 and so ends no piece "
            "here: connect n to a terminal, or delete the pin",
            str(caught.exception),
        )

    def test_cells_drawn_elsewhere_stand_for_what_they_hold(self) -> None:
        """A wire that reaches only pins of cells drawn elsewhere doesn't
        float: X1 and X2 are an inverter's cell from a GDS, whose pins are
        all that a parent knows of it, and mid joins X1's y to X2's a."""
        pins = [
            Pin(net, "m4", Rect(1000 * i, 0, 1000 * i + 500, 500))
            for i, net in enumerate(("a", "y", "vdd", "vss"))
        ]
        drawn = Cell.from_gds(inverter(units.um(1), self.pdk).name, b"GDS", pins)
        layout = Layout(chain(NoParameters(), self.pdk), self.pdk)
        layout.cell.place("X1", drawn)
        layout.cell.place("X2", drawn).move(0, 2000)
        for rect in (
            Rect(1000, 0, 1500, 1500),
            Rect(0, 1000, 1500, 1500),
            Rect(0, 1000, 500, 2500),
        ):
            _add(layout, "m4", rect, "mid")
        for net, rect in (
            ("a", Rect(0, 0, 500, 500)),
            ("y", Rect(1000, 2000, 1500, 2500)),
            ("vdd", Rect(2000, 0, 2500, 2500)),
            ("vss", Rect(3000, 0, 3500, 2500)),
        ):
            _add(layout, "m4", rect, net)
            _pin(layout, net, "m4", rect)
        layout.finish()

    def test_a_pin_may_span_several_shapes_of_its_net(self) -> None:
        """A pin is on its net's metal, however its shapes are fractured:
        vss's pin over two shapes end to end, as a tap row's rail exported
        to both edges is one pin over its pieces and the rail."""
        pins = [
            Pin(net, "m4", Rect(1000 * i, 0, 1000 * i + 500, 500))
            for i, net in enumerate(("a", "y", "vdd", "vss"))
        ]
        drawn = Cell.from_gds(inverter(units.um(1), self.pdk).name, b"GDS", pins)
        layout = Layout(chain(NoParameters(), self.pdk), self.pdk)
        layout.cell.place("X1", drawn)
        layout.cell.place("X2", drawn).move(0, 2000)
        for rect in (
            Rect(1000, 0, 1500, 1500),
            Rect(0, 1000, 1500, 1500),
            Rect(0, 1000, 500, 2500),
        ):
            _add(layout, "m4", rect, "mid")
        for net, rect in (
            ("a", Rect(0, 0, 500, 500)),
            ("y", Rect(1000, 2000, 1500, 2500)),
            ("vdd", Rect(2000, 0, 2500, 2500)),
        ):
            _add(layout, "m4", rect, net)
            _pin(layout, net, "m4", rect)
        _add(layout, "m4", Rect(3000, 0, 3500, 1200), "vss")
        _add(layout, "m4", Rect(3000, 1200, 3500, 2500), "vss")
        _pin(layout, "vss", "m4", Rect(3000, 0, 3500, 2500))
        layout.finish()

    def test_a_pin_over_a_gap_in_its_nets_metal_is_refused(self) -> None:
        """A pin must be covered by its net's metal, not only overlap it:
        vss's pin spans a 0.5 um gap between two bars of vss, which a
        bridge above joins, so that its metal is one piece, connected
        around the gap, and only the pin's cover finds the gap."""
        pins = [
            Pin(net, "m4", Rect(1000 * i, 0, 1000 * i + 500, 500))
            for i, net in enumerate(("a", "y", "vdd", "vss"))
        ]
        drawn = Cell.from_gds(inverter(units.um(1), self.pdk).name, b"GDS", pins)
        layout = Layout(chain(NoParameters(), self.pdk), self.pdk)
        layout.cell.place("X1", drawn)
        layout.cell.place("X2", drawn).move(0, 2000)
        for rect in (
            Rect(1000, 0, 1500, 1500),
            Rect(0, 1000, 1500, 1500),
            Rect(0, 1000, 500, 2500),
        ):
            _add(layout, "m4", rect, "mid")
        for net, rect in (
            ("a", Rect(0, 0, 500, 500)),
            ("y", Rect(1000, 2000, 1500, 2500)),
            ("vdd", Rect(2000, 0, 2500, 2500)),
        ):
            _add(layout, "m4", rect, net)
            _pin(layout, net, "m4", rect)
        for rect in (
            Rect(3000, 0, 3500, 2500),
            Rect(4000, 0, 4500, 2500),
            Rect(3000, 2000, 4500, 2500),
        ):
            _add(layout, "m4", rect, "vss")
        over = Rect(3000, 0, 4500, 500)
        _pin(layout, "vss", "m4", over)
        with self.assertRaises(LayoutError) as caught:
            layout.finish()
        problems = str(caught.exception)
        self.assertIn(f"pin vss at m4 {over} is not on a shape of its net", problems)
        # The gap and the pin's are all that's wrong: the metal is one
        # piece, at its layer's widths and spaces.
        self.assertNotIn("floats", problems)
        self.assertNotIn("space", problems)

    def test_pins_are_on_shapes_of_their_net(self) -> None:
        _drawn_inverter(self.layout)
        (y,) = [pin for pin in self.layout.cell.pins if pin.net == "y"]
        _pin(self.layout, "a", y.layer, y.rect)
        self._fails(
            re.escape(f"pin a at {y.layer} {y.rect} is not on a shape of its net")
        )

    def test_shapes_are_on_the_grid(self) -> None:
        _drawn_inverter(self.layout)
        _add(self.layout, "m2", Rect(100_000, 0, 101_002, 1000), "a")
        self._fails(re.escape("off the 5 nm grid: m2 (100, 0)-(101.002, 1) um (a)"))

    def test_blocks_are_placed_on_the_grid(self) -> None:
        layout = _two(units.um(2), self.pdk)
        x1 = layout.cell.place(
            "X1",
            layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk),
        )
        x2 = layout.cell.place(
            "X2",
            layout.children.cell("X2", layout.schematic.instance("X2"), layout.pdk),
        )
        x2.place(left=x1.bbox.x1 + 2003, bottom=x1.bbox.y0)
        with self.assertRaisesRegex(
            LayoutError, rf"off the 5 nm grid: X2 at \({x2.transform.x / 1000:g}, "
        ):
            layout.finish()

    def test_nets_of_blocks_are_named_as_in_the_parent(self) -> None:
        layout = _two(units.um(2), self.pdk)
        _place_two(layout)
        x1 = layout.cell.instances[0]
        _add(layout, "m3", x1.pin("a").rect, "vdd")
        with self.assertRaisesRegex(LayoutError, "a and vdd are shorted: m3"):
            layout.finish()


class ShapesTest(unittest.TestCase):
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

    def test_g13_scope_accepts_poly_pads_but_metal_widths_only(self) -> None:
        self.layout.state(no_end_pads(layers="poly", why="measured gate load"))
        with self.assertRaisesRegex(LayoutError, "unknown layers poly"):
            self.layout.state(least_widths(layers="poly", why="measured gate load"))
        with self.assertRaisesRegex(LayoutError, "unknown nets"):
            self.layout.state(least_widths("absent", why="measured load"))
        with self.assertRaisesRegex(LayoutError, "why"):
            self.layout.state(no_end_pads("a", why=""))
        self.layout.state(no_notch_fill("a", layers="poly", why="measured load"))
        with self.assertRaisesRegex(LayoutError, "why"):
            self.layout.state(no_notch_fill("y", why=""))
        self.layout.state(least_end_caps("a", why="measured gate load"))
        with self.assertRaisesRegex(LayoutError, "why"):
            self.layout.state(least_end_caps("y", why=""))
        self.layout.state(least_enclosures("y", layers="m1", why="measured load"))
        with self.assertRaisesRegex(LayoutError, "unknown layers poly"):
            self.layout.state(least_enclosures(layers="poly", why="measured load"))
        self.layout.state(least_spaces("y", layers="m1", why="pinned pins"))
        with self.assertRaisesRegex(LayoutError, "of no net"):
            self.layout.state(least_spaces("y", layers="diff", why="pinned rows"))
        self.layout.state(least_spaces(layers="diff", why="pinned rows"))
        self.assertEqual(self.layout.tech.least_rows, {"diff"})
        self.layout.cell.add("m1", Rect(0, 0, 230, 230), "a", cell_pb2.Shape.BLOCK)
        with self.assertRaisesRegex(LayoutError, "before anything is drawn"):
            self.layout.state(least_spaces(layers="poly", why="pinned rows"))

    def test_g13_records_the_direction_of_each_of_two_ends(self) -> None:
        """A generated via1 cut of p where two narrow m1 lines end, one
        along x and one along y, with no landing of its own to pad them,
        under an m2 line that leaves it up, and q's m1 crowding both pads
        out: the pass judges two ends of one cut on m1, and each of its
        outcomes says its line's direction, which a reader of the outcomes
        tells them apart by (signoff/records, the crate `signoff_records`),
        where a cell without
        subcells records none for a cut's one end on a metal, as on m2."""
        netlist = Netlist()
        block = netlist.build(
            "two_ends", [inout("p", no_connect=True), inout("q", no_connect=True)]
        )
        layout = Layout(block, self.pdk)
        layout.cell.add(
            "res_mk", Rect(-3000, -3000, 3000, 3000), "", cell_pb2.Shape.BLOCK
        )
        layout.cell.add("m1", Rect(-2000, -140, 140, 140), "p", cell_pb2.Shape.BLOCK)
        layout.cell.add("m1", Rect(-140, -2000, 140, 140), "p", cell_pb2.Shape.BLOCK)
        layout.cell.pin("p", "m1", Rect(-2000, -140, -1500, 140))
        layout._add_generated("via1", Rect(-130, -130, 130, 130), "p")
        layout.cell.add("m2", Rect(-140, -140, 140, 2000), "p", cell_pb2.Shape.BLOCK)
        layout.cell.add("m1", Rect(260, -2000, 540, 2000), "q", cell_pb2.Shape.BLOCK)
        layout.cell.add("m1", Rect(-2000, 260, 540, 540), "q", cell_pb2.Shape.BLOCK)
        layout.cell.pin("q", "m1", Rect(260, -2000, 540, -1500))
        cell = layout.finish()
        (cut,) = [s for s in cell.shapes if s.layer == "via1"]
        ends = [o for o in cell.end_pad_outcomes if o.cut == cut]
        self.assertEqual(
            sorted((o.along, o.drawn) for o in ends if o.metal == "m1"),
            [("x", False), ("y", False)],
        )
        self.assertEqual({o.along for o in ends if o.metal == "m2"}, {""})

    def test_g13_direct_via_end_pad_uses_existing_rail(self) -> None:
        for width, opted, pad_expected in (
            (500, False, True),
            (500, True, False),
            (600, False, False),
        ):
            netlist = Netlist()
            layout = Layout(
                netlist.build("cut_rail", [inout("p", no_connect=True)]), self.pdk
            )
            # A marker, which no rule of these holds, to give the cell its box.
            layout.cell.add(
                "res_mk", Rect(-2000, -2000, 2000, 2000), "", cell_pb2.Shape.BLOCK
            )
            rail = Rect(-1500, -width // 2, 1500, width // 2)
            layout.cell.add("m1", rail, "p", cell_pb2.Shape.BLOCK)
            layout.cell.pin("p", "m1", Rect(-1500, -width // 2, -1000, width // 2))
            if opted:
                layout.state(no_end_pads("p", layers="m1", why="measured load"))
            _via(layout, "p", 1200, 0, "m1", "m2", cuts=2)
            cell = layout.finish()
            self.assertTrue(any(s.layer == "via1" for s in cell.shapes))
            self.assertEqual(
                any(o.drawn and o.metal == "m1" for o in cell.end_pad_outcomes),
                pad_expected,
            )
            if opted:
                self.assertTrue(
                    any(
                        o.metal == "m1" and o.statement_why == "measured load"
                        for o in cell.end_pad_outcomes
                    )
                )

    def test_g13_fills_the_notch_between_two_pads_unless_declined(self) -> None:
        """Two vias of p at the ends of two m1 lines, whose pads would stand
        nearer each other than m1's space: `finish` draws both with p's
        metal between them, and a `no_notch_fill` statement keeps both out,
        each outcome with the statement's reason."""
        for declined in (False, True):
            netlist = Netlist()
            layout = Layout(
                netlist.build("notched_pads", [inout("p", no_connect=True)]), self.pdk
            )
            # A marker, which no rule of these holds, to give the cell its box.
            layout.cell.add(
                "res_mk", Rect(-3000, -3000, 3000, 3000), "", cell_pb2.Shape.BLOCK
            )
            for x in (-290, 290):
                layout.cell.add(
                    "m1", Rect(x - 140, -2000, x + 140, 190), "p", cell_pb2.Shape.BLOCK
                )
                _via(layout, "p", x, 0, "m1", "m2", landed=("m1", "m2"))
            layout.cell.add(
                "m1", Rect(-430, -2000, 430, -1700), "p", cell_pb2.Shape.BLOCK
            )
            layout.cell.add(
                "m2", Rect(-2000, -140, 2000, 140), "p", cell_pb2.Shape.BLOCK
            )
            layout.cell.pin("p", "m2", Rect(-2000, -140, -1500, 140))
            if declined:
                layout.state(no_notch_fill("p", layers="m1", why="measured load"))
            cell = layout.finish()
            m1 = [o for o in cell.end_pad_outcomes if o.metal == "m1"]
            self.assertEqual(len(m1), 2)
            self.assertEqual([o.drawn for o in m1], [not declined] * 2)
            fills = [
                s
                for s in cell.shapes
                if s.layer == "m1" and s.relaxed_strip and s.rect.x0 < 0 < s.rect.x1
            ]
            self.assertEqual(len(fills), 0 if declined else 1)
            if declined:
                self.assertEqual(
                    [(o.blocker, o.statement_why) for o in m1],
                    [("no_notch_fill", "measured load")] * 2,
                )

    def test_g13_finish_records_only_stated_available_width(self) -> None:
        for opted in (False, True):
            netlist = Netlist()
            layout = Layout(
                netlist.build("width_rail", [inout("p", no_connect=True)]), self.pdk
            )
            # A marker, which no rule of these holds, to give the cell its box.
            layout.cell.add(
                "res_mk", Rect(-2000, -3000, 2000, 3000), "", cell_pb2.Shape.BLOCK
            )
            line = Rect(-140, -2000, 140, 2000)
            layout.cell.add("m3", line, "p", cell_pb2.Shape.BLOCK)
            layout.cell.pin("p", "m3", Rect(-140, -2000, 140, -1500))
            if opted:
                layout.state(least_widths("p", layers="m3", why="measured pin load"))
            cell = layout.finish()
            self.assertEqual(len(cell.g13_lines), int(opted))
            self.assertEqual(
                any(s.relaxed_strip and s.layer == "m3" for s in cell.shapes),
                not opted,
            )
            if opted:
                self.assertEqual(cell.g13_lines[0].statement, "least_widths")
                self.assertEqual(cell.g13_lines[0].why, "measured pin load")

    def test_g13_records_the_same_whatever_the_order_of_drawing(self) -> None:
        """A line of a, which G13 would widen, between two nets' metal that
        each leave it no room, or two nets' pins where it would widen: in
        every order of drawing the metal and the pins, G13 names the same
        of them, and the cell's golden hashes are the same. Named by the
        first drawn, b's in one order and c's in another, the reason in the
        cell's G13 outcomes changed its golden hashes, no shape moved."""
        cases = {
            "neighbours": (
                {
                    "a": Rect(-140, -2000, 140, 2000),
                    "b": Rect(-850, -2000, -450, 2000),
                    "c": Rect(450, -2000, 850, 2000),
                },
                {
                    "a": Rect(-140, 1500, 140, 2000),
                    "b": Rect(-850, 1500, -450, 2000),
                    "c": Rect(450, 1500, 850, 2000),
                },
                "no room: b's m3",
            ),
            "pins": (
                {
                    "a": Rect(-140, -2000, 140, 2000),
                    "b": Rect(-560, 0, -150, 2000),
                    "c": Rect(150, 0, 560, 2000),
                },
                {
                    "a": Rect(-140, -2000, 140, -1500),
                    "b": Rect(-160, 0, -150, 2000),
                    "c": Rect(150, 0, 160, 2000),
                },
                "no room: b's pin",
            ),
        }
        for case, (metal, pins, reason) in cases.items():
            hashes: set[str] = set()
            for order in itertools.permutations("abc"):
                with self.subTest(case=case, order=order):
                    netlist = Netlist()
                    layout = Layout(
                        netlist.build(
                            "drawing_order",
                            [inout(net, no_connect=True) for net in "abc"],
                        ),
                        self.pdk,
                    )
                    # A marker, which no rule of these holds, to give the
                    # cell its box.
                    layout.cell.add(
                        "res_mk",
                        Rect(-3000, -3000, 3000, 3000),
                        "",
                        cell_pb2.Shape.BLOCK,
                    )
                    for net in order:
                        layout.cell.add("m3", metal[net], net, cell_pb2.Shape.BLOCK)
                    for net in reversed(order):
                        layout.cell.pin(net, "m3", pins[net])
                    cell = layout.finish()
                    self.assertEqual(
                        [(o.line.net, o.reason) for o in cell.g13_outcomes],
                        [("a", reason)],
                    )
                    drawn = golden.golden(
                        golden.drawn("x", golden.cell_drawing(cell, {}, ""))
                    ).drawn
                    hashes.add(drawn.sha256 + drawn.other_sha256)
            self.assertEqual(len(hashes), 1, case)

    def test_the_rows_least_spaces_are_recorded_in_the_cell(self) -> None:
        """A statement that the rows keep a figure at the PDK's least is in
        the finished cell, for the sign-off table to name; one of metal
        isn't."""
        netlist = Netlist()
        layout = Layout(
            netlist.build("pinned_rows", [inout("p", no_connect=True)]), self.pdk
        )
        layout.state(least_spaces(layers="diff", why="pinned columns"))
        layout.state(least_spaces("p", layers="m3", why="pinned pins"))
        layout.cell.add(
            "res_mk", Rect(-2000, -3000, 2000, 3000), "", cell_pb2.Shape.BLOCK
        )
        layout.cell.add("m3", Rect(-200, -2000, 200, 2000), "p", cell_pb2.Shape.BLOCK)
        layout.cell.pin("p", "m3", Rect(-200, -2000, 200, -1500))
        cell = layout.finish()
        self.assertEqual(
            cell.least_rows, [RelaxationStatement((), ("diff",), "pinned columns")]
        )

    def test_g13_statements_of_one_kind_cover_each_line_once(self) -> None:
        self.layout.state(least_widths("a", layers="m3", why="measured load"))
        with self.assertRaisesRegex(LayoutError, "covers a's lines on m3 too"):
            self.layout.state(least_widths(layers="m3", why="measured wiring"))
        with self.assertRaisesRegex(LayoutError, "covers a's lines on m3 too"):
            self.layout.state(least_widths(("a", "y"), why="measured wiring"))
        self.layout.state(least_widths("a", layers="m2", why="measured wiring"))
        self.layout.state(least_widths("y", layers="m3", why="measured wiring"))
        self.layout.state(no_end_pads("a", layers="m3", why="measured load"))
        with self.assertRaisesRegex(LayoutError, "covers a's lines on m3 too"):
            self.layout.state(no_end_pads(why="measured wiring"))

    def test_g13_opt_out_of_a_paired_net_covers_its_mirror_image(self) -> None:
        layout = Layout(_differential(self.pdk, load=False, pairs=True), self.pdk)
        with self.assertRaisesRegex(
            LayoutError, "inp's mirror image inn needs the same opt-out"
        ):
            layout.state(least_widths("inp", layers="m3", why="measured load"))
        with self.assertRaisesRegex(
            LayoutError, "inn's mirror image inp needs the same opt-out"
        ):
            layout.state(no_end_pads("inn", why="measured load"))
        layout.state(least_widths(("inn", "inp"), layers="m3", why="measured load"))
        layout.state(
            no_end_pads("inp", why="measured load"),
            no_end_pads("inn", why="measured load"),
        )

    def test_g13_pads_no_contact_on_m1_and_judges_each_cut_once(self) -> None:
        """The inverter's source and drain straps land on their contacts
        on m1, which DMF.5 doesn't read: no pad there. Each cut's end is
        judged once, however often the pad loop reads the cuts again."""
        layout = Layout(inverter(units.um(1), self.pdk), self.pdk)
        inverter_case.draw_inverter(layout)
        cell = layout.finish()
        self.assertTrue(cell.end_pad_outcomes)
        self.assertFalse(
            [
                o
                for o in cell.end_pad_outcomes
                if o.cut.layer == "contact" and o.metal != "poly"
            ]
        )
        judged = [(o.cut, o.metal) for o in cell.end_pad_outcomes]
        self.assertEqual(len(judged), len(set(judged)))

    def test_g13_keeps_other_nets_off_gates_that_ask_for_no_unrelated_metal(
        self,
    ) -> None:
        """M1 and M2, matched precisely, ask for no unrelated conductors over
        their gates: G13 adds none but their terminals' nets' there. M3 and
        M4, matched moderately, and M0, in no group, keep nothing off."""
        rows = testing.rows_of("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", sd="up")
        layout = Layout(
            _differential(
                self.pdk, load=True, pairs=False, mirrored=True, grouped=True
            ),
            self.pdk,
        )
        layout.place_rows(*rows)
        kept = layout._kept_off_gates()
        self.assertEqual(
            sorted({tuple(sorted(gate.nets)) for gate in kept}),
            [("inn", "t", "vss", "y"), ("inp", "t", "vss", "x")],
        )
        self.assertEqual(len(kept), 4)
        plain = Layout(
            _differential(self.pdk, load=True, pairs=False, mirrored=True),
            self.pdk,
        )
        plain.place_rows(*rows)
        self.assertEqual(plain._kept_off_gates(), [])

    def test_g13_keeps_nothing_off_a_group_that_the_layout_waives_but_same_metal(
        self,
    ) -> None:
        """The layout's own waiver of M1 and M2 names their group whole: G13
        keeps no net off their gates, as the lowering keeps nothing of its
        own routing off them. A statement of the same metal of M1 and M2
        keeps every net off them still, waived or not."""
        rows = testing.rows_of("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", sd="up")
        block = _differential(
            self.pdk, load=True, pairs=False, mirrored=True, grouped=True
        )
        waiver = allow_unrelated_conductors("M1", "M2", why="the tail's strap")

        def kept(*statements: Any) -> list[tuple[Rect, frozenset[str]]]:
            layout = Layout(block, self.pdk)
            layout.place_rows(*rows)
            layout.state(*statements)
            return sorted(
                ((k.rect, k.nets) for k in layout._kept_off_gates()),
                key=lambda k: (k[0].x0, k[0].y0, sorted(k[1])),
            )

        held = kept()
        self.assertEqual(len(held), 4)
        self.assertEqual(kept(waiver), [])
        same = same_metal("M1", "M2", coverage="none")
        self.assertEqual(kept(waiver, same), [(rect, frozenset()) for rect, _ in held])
        self.assertEqual(
            kept(same),
            sorted(
                [*held, *((rect, frozenset()) for rect, _ in held)],
                key=lambda k: (k[0].x0, k[0].y0, sorted(k[1])),
            ),
        )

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
    """Gaps between native rows held equal, a statement by the rows' names
    (`alike`; decisions/routing.md, "Gaps held equal are a
    statement by the rows' names, ..."): refused where malformed, or before
    `place_rows`, and recorded by `finish` with each gap as drawn."""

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

    def test_it_is_refused_before_place_rows(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        layout = Layout(inverter(units.um(1), pdk), pdk)
        with self.assertRaisesRegex(LayoutError, "state techniques after place_rows"):
            layout.state(alike(("vdd", "pmos"), ("nmos", "vss"), why=self.WHY))

    def test_finish_records_the_gaps_as_drawn(self) -> None:
        # The inverter's taps' gaps to its transistor rows, held equal: the
        # cell records each with its width between the rows' envelopes as
        # the rows finally stand, placed again where the lowering put them.
        pdk = pdk_lib.load("gf180mcuD")
        layout = Layout(inverter(units.um(1), pdk), pdk)
        inverter_case.place_inverter(layout)
        layout.state(alike(("vdd", "pmos"), ("nmos", "vss"), why=self.WHY))
        layout.leave_open("m3", "m4", why="the test draws no parent over it")
        graph_texts.drawn(layout, inverter_case.ROUTING)
        cell = layout.finish()
        placed = layout.native_rows
        assert placed is not None
        rows = {r.declaration.name: r.envelope for r in placed.rows}
        widths = [
            rows[upper].y0 - rows[lower].y1
            for upper, lower in (("vdd", "pmos"), ("nmos", "vss"))
        ]
        self.assertEqual(widths[0], widths[1])
        self.assertEqual(
            cell.gaps_alike,
            [
                GapsAlikeStatement(
                    (("vdd", "pmos", widths[0]), ("nmos", "vss", widths[1])),
                    self.WHY,
                )
            ],
        )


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


class SingleCutsTest(unittest.TestCase):
    """A block states the nets whose connections keep single cuts
    (`single_cuts`), before `place_rows` or after it, which places the rows
    again where they stood with their heads on those nets one cut
    (`_replaced`); its parameters state them for its procedural layout
    (`parameters_single_cuts`); and the layout refuses a statement that
    can't hold, stating none of those that it is given (lowering.md, "Single
    cuts")."""

    def setUp(self) -> None:
        # The inverter's picture states no single cuts on sky130A.
        self.pdk = pdk_lib.load("sky130A")

    def heads(self, layout: Layout) -> list[tuple[str, Rect]]:
        """The cuts on a, its gates' heads', from poly up to m1."""
        layers = {c.name for c in layout.tech.stack("poly", "m1")}
        return sorted(
            (s.layer, s.rect)
            for s in layout.cell.shapes
            if s.layer in layers and s.net == "a"
        )

    def test_heads_on_a_stated_net_hold_one_cut(self) -> None:
        heads: dict[str, list[tuple[str, Rect]]] = {}
        gaps: dict[str, list[int]] = {}
        for when in ("unstated", "before", "after"):
            layout = Layout(inverter(units.um(1), self.pdk), self.pdk)
            if when == "before":
                layout.state(single_cuts("a", why="the test's subject"))
            native = inverter_case.place_inverter(layout)
            if when == "after":
                layout.state(single_cuts("a", why="the test's subject"))
                native = layout.native_rows
                assert native is not None
            heads[when] = self.heads(layout)
            gaps[when] = [
                native.rows[i].envelope.y0 - native.rows[j].envelope.y1
                for i, j in native.adjacent
            ]
        self.assertEqual(heads["after"], heads["before"])
        self.assertLess(len(heads["before"]), len(heads["unstated"]))
        # Placed again at the gaps at which they stood.
        self.assertEqual(gaps["after"], gaps["unstated"])

    def test_heads_drawn_again_measure_the_rows_again(self) -> None:
        # The inverter's gate heads face each other between its rows, which
        # stand nearer with a's heads at one cut, so that their n-diffusion
        # stands nearer the n-well at their least: on sky130A's rules varied
        # to step the latch-up distance from 6 um to 9 um at a space between
        # the two, a's single cuts stated after the rows, as a layout or a
        # snapshot states them, draw the heads again, and the rows' reaches
        # and steps, measured with every gap at its least, are those of the
        # rows placed with them stated before.
        def space(pdk: pdk_lib.Pdk, stated: bool) -> float:
            layout = Layout(inverter(units.um(1), pdk), pdk)
            if stated:
                layout.state(single_cuts("a", why="the test's subject"))
            native = inverter_case.place_inverter(layout)
            nmos = next(r for r in native.rows if r.declaration.name == "nmos")
            drawn = distance.Drawing.of(native.shapes)
            return distance.Distances(drawn).well_space(nmos.active, 50_000)

        two, one = space(self.pdk, False), space(self.pdk, True)
        self.assertNotEqual(two, one)
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        rules = descriptor.signoff.tap_distance.limits.rules
        del rules[:]
        rule = rules.add(device_class="core", well_space_within_nm=50_000)
        rule.steps.add(distance_nm=6000)
        rule.steps.add(well_space_nm=round((two + one) / 2), distance_nm=9000)
        pdk = pdk_lib.Pdk(descriptor)
        fresh = Layout(inverter(units.um(1), pdk), pdk)
        fresh.state(single_cuts("a", why="the test's subject"))
        expected = inverter_case.place_inverter(fresh)
        for how in ("layout", "snapshot"):
            with self.subTest(how=how):
                layout = Layout(inverter(units.um(1), pdk), pdk)
                placed = inverter_case.place_inverter(layout)
                self.assertNotEqual(placed.stepped, expected.stepped)
                if how == "layout":
                    layout.state(single_cuts("a", why="the test's subject"))
                    again = layout.native_rows
                else:
                    snapshot = layout.snapshot()
                    again = snapshot.state(
                        single_cuts("a", why="the test's subject")
                    ).native_rows
                assert again is not None
                self.assertEqual(
                    (again.reaches, again.stepped),
                    (expected.reaches, expected.stepped),
                )

    def test_stated_after_other_drawing_is_refused(self) -> None:
        layout = Layout(inverter(units.um(1), self.pdk), self.pdk)
        inverter_case.place_inverter(layout)
        _via(layout, "a", 0, 0, "m1", "m2")
        with self.assertRaisesRegex(
            LayoutError, "state single_cuts before drawing anything but the rows"
        ):
            layout.state(single_cuts("a", why="the test's subject"))
        self.assertEqual(layout.single_cuts(), ())

    def test_statements_that_it_refuses_state_none(self) -> None:
        layout = Layout(_differential(self.pdk, load=False, pairs=True), self.pdk)
        stated = single_cuts("bias", why="the test's subject")
        layout.state(stated)
        for statement, message in (
            (single_cuts("nosuch", why="w"), r"nosuch is not a net of"),
            (single_cuts(("t", "bias"), why="w"), r"bias already keep single cuts"),
            (
                single_cuts("x", why="w"),
                r"x's image under the schematic's symmetry, y, keeps two cuts",
            ),
        ):
            with self.subTest(str(statement)):
                with self.assertRaisesRegex(LayoutError, message):
                    layout.state(single_cuts("vss", why="w"), statement)
                self.assertEqual(layout.single_cuts(), (stated,))
        for nets, why, message in (
            ((), "w", r"name a net, or nets, that keep single cuts"),
            ("t", " ", r"say why the nets keep single cuts"),
        ):
            with self.subTest(nets=nets, why=why):
                with self.assertRaisesRegex(LayoutError, message):
                    single_cuts(nets, why=why)
        # A net and its image together hold.
        layout.state(single_cuts(("x", "y"), why="the test's subject"))

    def test_statements_at_vias_that_it_refuses_state_none(self) -> None:
        """Statements that name vias (`at`) may share a net, each with its
        reason, but not a via, nor a net with a statement of the net whole;
        and a net stated at vias doesn't need its image stated, as the
        lowering holds the vias' images (via_choices.rs's `stated_vias`).
        """
        layout = Layout(_differential(self.pdk, load=False, pairs=True), self.pdk)
        stated = single_cuts("bias", at="v1", why="the test's subject")
        layout.state(stated)
        for statement, message in (
            (
                single_cuts("bias", why="w"),
                r"bias would keep single cuts at every connection, by "
                r"single_cuts\(.bias., why='w'\), and at the vias that "
                r"single_cuts\(.bias., at=.v1., .*\) names",
            ),
            (
                single_cuts(("t", "bias"), at=("v0", "v1"), why="w"),
                r"names v1 too",
            ),
        ):
            with self.subTest(str(statement)):
                with self.assertRaisesRegex(LayoutError, message):
                    layout.state(single_cuts("vss", why="w"), statement)
                self.assertEqual(layout.single_cuts(), (stated,))
        for at, message in (
            (("v", "v"), r"names v twice"),
            (("v", " "), r"name each via that keeps one cut \(at=...\)"),
        ):
            with self.subTest(at=at):
                with self.assertRaisesRegex(LayoutError, message):
                    single_cuts("t", at=at, why="w")
        other = single_cuts("bias", at="v2", why="another reason")
        image = single_cuts("x", at="vx", why="w")
        layout.state(other, image)
        self.assertEqual(layout.single_cuts(), (stated, other, image))
        # A net stated whole whose image is stated by its vias.
        with self.assertRaisesRegex(
            LayoutError,
            r"y's image under the schematic's symmetry, x, is stated by its "
            r"vias: state both whole or both by their vias",
        ):
            layout.state(single_cuts("y", why="w"))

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
        # A layout that states them before it draws, as a procedural
        # layout's host does, draws a's heads with fewer cuts.
        drawn = Layout(stated_inverter(p, self.pdk), self.pdk)
        drawn.state(*parameters_single_cuts(p))
        inverter_case.draw_inverter(drawn)
        drawn.finish()
        self.assertEqual(drawn.single_cuts(), stated)
        self.assertEqual(
            drawn.cell.single_cuts,
            [SingleCutsStatement(("a",), "the test's subject")],
        )
        unstated = Layout(inverter(units.um(1), self.pdk), self.pdk)
        inverter_case.draw_inverter(unstated)
        self.assertLess(len(self.heads(drawn)), len(self.heads(unstated)))


def _matched_pair(pdk: pdk_lib.Pdk, matched: bool = True) -> Block:
    """A pair of NMOS, M1 and M2, minimally matched where `matched`, and an
    unmatched M3 beside them, their sources and bodies on b."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for k in (1, 2, 3):
        nmos = core.nmos(w=1000, l=2 * core.min_length_nm)
        netlist.add(f"M{k}", nmos, d=f"d{k}", g=f"g{k}", s="b", b="b")
    if matched:
        netlist.add_intents(*minimal_match(("M1", "M2")))
    ports = [inp(f"g{k}") for k in (1, 2, 3)] + [out(f"d{k}") for k in (1, 2, 3)]
    return netlist.build("pair" if matched else "unmatched", ports)


class NoMatchedEnclosuresTest(unittest.TestCase):
    """What a block can't state of its matched devices' least enclosures
    (`no_matched_enclosures`), refused through `Layout.state`, which checks
    a statement by the layout's own validator (state.rs's
    `no_matched_enclosures_problem`): a matched group named in part, as a
    group's members' cuts are drawn alike; a device that is no matched one;
    a statement after the rows, which draw by it; on a PDK that holds no
    figure for a matched device's cuts, and of a block with no matched
    device, as it declines nothing there."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def test_what_it_can_t_state_is_refused(self) -> None:
        block = _matched_pair(self.pdk)
        for devices, wrong in (
            (("M1",), "names M1 of the matched group M1, M2 but not M2"),
            (("M3",), "M3 is no matched transistor or resistor"),
        ):
            with self.subTest(devices=devices):
                with self.assertRaisesRegex(LayoutError, wrong):
                    Layout(block, self.pdk).state(
                        no_matched_enclosures(devices, why="a test's")
                    )
        late = Layout(block, self.pdk)
        case_drawing.rows(
            late, "late.stk", text=case_drawing.picture("M1 M2 M3\ntap b", sd="down")
        )
        with self.assertRaisesRegex(LayoutError, "before anything is drawn"):
            late.state(no_matched_enclosures(why="a test's"))
        held_none = unheld(self.pdk)
        with self.assertRaisesRegex(LayoutError, "nothing to decline"):
            Layout(_matched_pair(held_none), held_none).state(
                no_matched_enclosures(why="a test's")
            )
        with self.assertRaisesRegex(
            LayoutError, "has no matched transistor or resistor"
        ):
            Layout(_matched_pair(self.pdk, matched=False), self.pdk).state(
                no_matched_enclosures(why="a test's")
            )

    def test_a_statement_of_its_whole_groups_holds(self) -> None:
        """The same layouts' statements that can hold: the matched group
        named whole, and every matched device, before anything is drawn."""
        block = _matched_pair(self.pdk)
        for devices in (("M1", "M2"), ()):
            with self.subTest(devices=devices):
                layout = Layout(block, self.pdk)
                stated = no_matched_enclosures(devices, why="a test's")
                layout.state(stated)
                self.assertEqual(layout.no_matched_enclosures(), (stated,))


class PassivesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_the_substrate_is_one_net(self) -> None:
        """Each row of resistors has a substrate tap for their body, so
        two rows of resistors with different body nets short them."""
        layout = Layout(_resistors(self.pdk, "vdd", "vss"), self.pdk)
        native = layout.place_rows(
            resistors("R0", name="r0"), resistors("R1", name="r1")
        )
        for k in (0, 1):
            for pin in (f"r{k}.R{k}.a", f"r{k}.R{k}.b", f"r{k}.rail"):
                shape = native.pins[pin]
                layout.cell.pin(shape.net, shape.layer, shape.rect)
        with self.assertRaisesRegex(
            LayoutError, "vdd and vss are shorted through the substrate"
        ):
            layout.finish()


class HierarchyTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_blocks_are_placed_cells(self) -> None:
        cell = _two_cell(units.um(2), self.pdk)
        self.assertEqual(cell.name, two(units.um(2), self.pdk).name)
        self.assertEqual(
            sorted(instance.cell.name for instance in cell.instances),
            sorted(inverter(units.um(w), self.pdk).name for w in (1, 2)),
        )
        for instance in cell.instances:
            self.assertEqual(instance.cell.instances, [])
            self.assertEqual(
                sorted({pin.net for pin in instance.cell.pins}),
                ["a", "vdd", "vss", "y"],
            )
        self.assertEqual(
            sorted({pin.net for pin in cell.pins}), ["a", "vdd", "vss", "y1", "y2"]
        )
        self.assertEqual(len(cell.library(self.pdk.name).cells), 3)

    def test_a_module_has_one_cell(self) -> None:
        # Parameters that differ only in how they are written make the same
        # module, so both instances place one cell.
        cell = _two_cell(units_pb2.Length(nm=1000), self.pdk)
        first, second = cell.instances
        self.assertIs(first.cell, second.cell)

    def test_a_module_has_one_layout(self) -> None:
        """X1, 1 um wide, and X2, 1000 nm, one module, whose cells two
        layouts drew."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                parent = _two(units_pb2.Length(nm=1000), pdk, other_inverter_layout)
                _place_two(parent)
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    parent.finish()

    def test_independent_hierarchies_may_choose_different_layouts(self) -> None:
        """Two layouts of `two` at one size, given X2's cells drawn by two
        layouts of the inverter, draw two cells of one name, neither
        restricted by the other, as each is given its children's cells;
        child_cells_test holds a parent's diagram drawn so, whose cache keys
        a cell by its children's cells too."""
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                params = units.um(2)
                first = _two_cell(params, pdk)
                first_library = first.library(name)
                second = _two_cell(params, pdk, other_inverter_layout)
                self.assertEqual(first.name, second.name)
                self.assertNotEqual(first.fingerprint(), second.fingerprint())
                self.assertEqual(
                    first.instances[1].cell.fingerprint(),
                    inverter_layout(params, pdk).fingerprint(),
                )
                self.assertEqual(
                    second.instances[1].cell.fingerprint(),
                    other_inverter_layout(params, pdk).fingerprint(),
                )
                self.assertEqual(first.library(name), first_library)
                self.assertEqual(len(second.library(name).cells), 3)

    def test_layout_conflicts_across_hierarchy_levels_fail_at_finish(self) -> None:
        nested = schematic_script(
            "nested",
            """
            ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
            instance("X1", child("two"), a = "a", y1 = "y", y2 = "y", vdd = "vdd", vss = "vss")
            instance("X2", child("inv"), a = "a", y = "y", vdd = "vdd", vss = "vss")
            """,
            parameters=units_pb2.Length,
            children={"two": two, "inv": inverter},
            module=__name__,
        )

        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                p = units.um(2)
                # X1's X2 drawn by the other layout, X2 by the inverter's.
                inner = _two_cell(p, pdk, other_inverter_layout)
                given = ChildCells(
                    [
                        ChildCell(two, p, inner.library(name), "two_layout"),
                        _child(inverter_layout, p, pdk),
                    ]
                )
                parent = Layout(nested(p, pdk), pdk, given)
                for name in ("X1", "X2"):
                    block = parent.schematic.instance(name)
                    parent.cell.place(name, parent.children.cell(name, block, pdk))
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    parent.finish()

    def test_a_failed_hierarchy_does_not_restrict_later_layouts(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                with self.assertRaisesRegex(
                    LayoutError, "two different cells are named inverter_"
                ):
                    _two_cell(units_pb2.Length(nm=1000), pdk, other_inverter_layout)
                cell = _two_cell(units.um(2), pdk, other_inverter_layout)
                self.assertEqual(len(cell.library(name).cells), 3)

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

    def test_every_instance_is_placed(self) -> None:
        partial = _two(units.um(4), self.pdk)
        partial.cell.place(
            "X1",
            partial.children.cell("X1", partial.schematic.instance("X1"), partial.pdk),
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"instance X2 is not placed \(in a row of cells, or Cell.place\)",
        ):
            partial.finish()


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

    def test_native_rows_keep_schematic_pair_checks(self) -> None:
        picture = (
            row("M1 | M2", name="pair", sd="up"),
            row("M0 | M0", name="tail", sd="down"),
            tap("vss", name="ground"),
        )
        undeclared = Layout(_differential(self.pdk, load=False, pairs=False), self.pdk)
        with self.assertRaisesRegex(LayoutError, "schematic"):
            undeclared.place_rows(*picture)
        self.assertFalse(undeclared.cell.shapes)
        declared = Layout(_differential(self.pdk, load=False, pairs=True), self.pdk)
        declared.place_rows(*picture)
        self.assertEqual(declared.drawn, {"M0": 2, "M1": 2, "M2": 2})

    def test_native_dummy_check_survives_authored_routing(self) -> None:
        native = self.layout.place_rows(
            dataclasses.replace(self.rows[0], dummies=1), self.rows[1]
        )
        for net in ("d", "g", "s"):
            shape = next(s for s in native.shapes if s.layer == "m1" and s.net == net)
            self.layout.cell.pin(net, shape.layer, shape.rect)
        # A geometry edit loses one of the promised end fingers. Finish must
        # still check the declaration, from the drawn shapes.
        channels = sorted(
            (s for s in self.layout.cell.shapes if s.layer == "diff" and not s.net),
            key=lambda s: s.rect.x0,
        )
        self.layout.cell.shapes.remove(channels[0])
        with self.assertRaisesRegex(LayoutError, "dummy|dummies"):
            self.layout.finish()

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
