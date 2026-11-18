"""The resistor-load preamplifier's pictures, its layout
(resistor_preamp_layout.py), are kept formatted, its pins reach the edges
that they are drawn to, a parent joins every port from m4 where the
block leaves m3 and m4 open to it, each load's terminals
are left on m2 by two landings, vdd's run spans strap to strap as wide as
the parameters state, the layout refuses the tail ratio, finger counts
and loads' strips that the picture isn't drawn for, and parameters
without a vdd width, and draws other sizes, but not the bias sweep's
longer bias devices, which sky130A's 6 um refuses. The tests of Ledare
that use these pictures are in framework_tests.
"""

import textwrap
import unittest
from functools import cache

from google.protobuf import text_format

from blocks.resistor_preamp import resistor_preamp_parameters
from blocks.resistor_preamp.resistor_preamp import resistor_preamp
from blocks.resistor_preamp.resistor_preamp_layout import (
    COLUMNS,
    HEADS,
    ROUTING,
    TECHNIQUES,
    draw_resistor_preamp,
    resistor_preamp_layout,
    techniques,
)
from blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ledare import units
from ledare.layout import child_cells
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, layout
from ledare.layout.routing.pictures import parse, width
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)

PDK = "sky130A"


def params() -> ResistorPreampParameters:
    return resistor_preamp_parameters.parameters(PDK)


@cache
def _default_layout() -> Layout:
    """The finished default drawing; changed parameters draw separately."""
    return resistor_preamp_layout.draw(params(), pdks.load(PDK))


@generator(
    parameters=ResistorPreampParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
)
def parent(p: ResistorPreampParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    child = resistor_preamp(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


@layout(schematic=resistor_preamp)
def under_parent(p: ResistorPreampParameters, layout: Layout) -> None:
    """The block's layout, leaving m3 and m4 open, as a block that a
    parent's connect routes over does: its wires on m4, their vias' pads
    on m3 (Layout.leave_open)."""
    draw_resistor_preamp(p, layout)
    layout.leave_open("m3", "m4", why="the test's parent joins its ports from m4")


class ResistorPreampLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, COLUMNS, HEADS):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_pins_reach_their_edges(self) -> None:
        # vdd and vss a strap each side over the cell's height; the outputs
        # from the loads to the top edge, where the schematic joins them, the
        # left one of outn and the right one of outp; the inputs and ibias
        # from the rows to the bottom edge, where it joins them, inn's on the
        # left, inp's on the right and ibias's on the axis. All m3.
        cell = _default_layout().cell
        box = cell.bbox
        pins = sorted(
            (pin.net, pin.layer, pin.rect.y0 == box.y0, pin.rect.y1 == box.y1)
            for pin in cell.pins
        )
        self.assertEqual(
            pins,
            sorted(
                [(net, "m3", True, True) for net in ("vdd", "vdd", "vss", "vss")]
                + [(net, "m3", False, True) for net in ("outn", "outp")]
                + [(net, "m3", True, False) for net in ("ibias", "inn", "inp")]
            ),
        )
        x = {pin.net: pin.rect.cx for pin in cell.pins if pin.net[-1] in "np"}
        self.assertLess(x["outn"], 0)
        self.assertLess(x["inn"], 0)
        self.assertEqual(x["outp"], -x["outn"])
        self.assertEqual(x["inp"], -x["inn"])
        (ibias,) = [pin for pin in cell.pins if pin.net == "ibias"]
        self.assertEqual(ibias.rect.cx, 0)

    def test_parent_joins_every_port(self) -> None:
        # A parent's connect finds a height that every pin of a net reaches:
        # the outputs' near the top, the inputs' at the bottom, and ibias's,
        # the shortest, above them.
        pdk = pdks.load(PDK)
        block = parent(params(), pdk)
        enclosing = Layout(block, pdk, child_cells.drawn(block, pdk, [under_parent]))
        enclosing.instance("X")
        for net in ("inp", "inn", "outp", "outn", "ibias", "vdd", "vss"):
            enclosing.connect(net)
        enclosing.finish()

    def test_each_load_terminal_is_left_by_two_cuts_on_m2(self) -> None:
        # Where the whole tail runs through one load, as with the inputs
        # held apart (the spec's steered states), a cut of via1 would carry
        # 1.40 of SKY130's limit and an m1 run from the terminal 1.04: so
        # each load's terminals are left on m2 by two landings, which share
        # their current (README.md, "Electromigration"), and the loads'
        # nets have no m1 but their terminals' and the landings' pads. Each
        # landing has at least two cuts of via1. At these sizes the two
        # vdd heads hold ten cuts in total, and each output's head four;
        # this test pins those totals, including the wider pads' extra cuts.
        drawn = _default_layout()
        native = drawn.native_rows
        assert native is not None
        (loads,) = [r.envelope for r in native.rows if r.declaration.name == "loads"]
        for net, count in (("vdd", 10), ("outn", 4), ("outp", 4)):
            with self.subTest(net=net):
                terminals = Rect.bounding(
                    s.rect
                    for s in native.shapes
                    if s.net == net and s.layer == "m1" and s.rect.overlaps(loads)
                )
                near = [
                    s
                    for s in drawn.cell.shapes
                    if s.net == net and s.rect.overlaps(loads)
                ]
                m1 = [s.rect for s in near if s.layer == "m1"]
                self.assertTrue(
                    all(terminals.contains(r) for r in m1), [str(r) for r in m1]
                )
                cuts = [s.rect for s in near if s.layer == "via1"]
                self.assertEqual(len(cuts), count)
                self.assertTrue(all(terminals.contains(r) for r in cuts))

    def test_heads_joins_vdds_run_from_strap_to_strap(self) -> None:
        # HEADS joins each upper terminal's two landings over its label, so
        # that vdd's run over the loads is one m2 wire from strap to strap,
        # as wide as the parameters state, and no strap's current has to
        # pass a landing's cut and the terminal's m1 to reach the far load.
        # Without it the cell stays connected, through the terminals' m1,
        # and passes LVS.
        cell = _default_layout().cell
        straps = sorted(
            (pin.rect for pin in cell.pins if pin.net == "vdd"), key=lambda r: r.x0
        )
        runs = [
            s.rect
            for s in cell.shapes
            if s.net == "vdd"
            and s.layer == "m2"
            and s.rect.x0 <= straps[0].x0
            and s.rect.x1 >= straps[1].x1
        ]
        self.assertEqual([r.height for r in runs], [300])

    def test_vdd_width_sizes_its_wires_from_m2_up(self) -> None:
        # The parameters state vdd's width (`vdd_width`), which sizes the
        # run over the loads and the straps, vdd's pins.
        p = params()
        p.vdd_width.CopyFrom(units.um(0.6))
        self.assertEqual(techniques(p), (*TECHNIQUES, width("vdd", 600)))
        cell = resistor_preamp_layout.draw(p, pdks.load(PDK)).cell
        straps = {pin.rect.width for pin in cell.pins if pin.net == "vdd"}
        self.assertEqual(straps, {600})

    def test_refuses_parameters_without_a_vdd_width(self) -> None:
        # Unset, each layer's least width would carry 1.08 of the limit; a
        # width is more than 0. Both are refused before placement.
        cases = (
            (None, "^the resistor-load preamplifier's parameters give no vdd_width"),
            (0, "^vdd_width is 0 nm; a width is more than 0$"),
        )
        for nm, refusal in cases:
            with self.subTest(nm=nm):
                p = params()
                if nm is None:
                    p.ClearField("vdd_width")
                else:
                    p.vdd_width.nm = nm
                with self.assertRaisesRegex(LayoutError, refusal):
                    techniques(p)
                layout = Layout(resistor_preamp(p, pdks.load(PDK)), pdks.load(PDK))
                with self.assertRaisesRegex(LayoutError, refusal):
                    draw_resistor_preamp(p, layout)
                self.assertFalse(layout.cell.shapes)

    def test_refuses_what_the_picture_isnt_drawn_for(self) -> None:
        # The picture is drawn for the parameter file's tail ratio and finger
        # counts (the quad's drains labelled place by place, the tail's
        # columns beside the replica, the reference's drain stubbed to the
        # replica's middle source) and two strips a load or more: anything
        # else is refused by name before anything is placed. A tail ratio of
        # 4 is the proto's default.
        pdk = pdks.load(PDK)
        cases = (
            ("input { fingers: 8 }", "each input transistor has 8 fingers"),
            ("tail_ratio: 2", "the tail ratio is 2, the picture's 8"),
            ("tail_ratio: 4", "the tail ratio is 4, the picture's 8"),
            ("tail_ratio: 16", "the tail ratio is 16, the picture's 8"),
            ("bias { fingers: 4 }", r"the reference \(M5\) has 4 fingers"),
            ("load_multiplier: 1", "each load has 1 strip"),
        )
        for change, refusal in cases:
            with self.subTest(change=change):
                p = params()
                text_format.Merge(change, p)
                layout = Layout(resistor_preamp(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, refusal):
                    draw_resistor_preamp(p, layout)
                self.assertFalse(layout.cell.shapes)

    def test_draws_other_sizes(self) -> None:
        # The pair's width, the loads' length and the bias devices' width and
        # length (twice as wide and 1 um long, whose tail rows are wider than
        # the quad) move contacts and rows, which the lowering places the
        # routing on; draw() finishes the cell, checking opens, shorts and
        # every device's terminals.
        pdk = pdks.load(PDK)
        for pair, length in ((32, 2), (96, 3)):
            with self.subTest(width=pair, length=length):
                p = params()
                p.input.w.CopyFrom(units.um(pair))
                p.load_length.CopyFrom(units.um(length))
                cell = resistor_preamp_layout.draw(p, pdk).cell
                self.assertGreater(cell.bbox.width, 0)
        p = params()
        p.bias.w.CopyFrom(units.um(9.6))
        p.bias.l.CopyFrom(units.um(1))
        self.assertGreater(resistor_preamp_layout.draw(p, pdk).cell.bbox.width, 0)

    def test_refuses_the_bias_sweeps_longer_bias_devices(self) -> None:
        # The bias sweep's longer bias devices, 16/1 um
        # (sweeps/bias.txtpb), set the replica's and the reference's
        # rows so tall that, with the 56 um input pair, the replica's
        # furthest point is 6.862 um from
        # the tap rows either side of them, beyond sky130A's 6 um, which
        # the rows refuse (README.md, "Reproducing comparisons").
        p = params()
        p.bias.w.CopyFrom(units.um(16))
        p.bias.l.CopyFrom(units.um(1))
        with self.assertRaisesRegex(
            LayoutError, r"is 6\.862 um from .* sky130A allows 6 um"
        ):
            resistor_preamp_layout.draw(p, pdks.load(PDK))


if __name__ == "__main__":
    unittest.main()
