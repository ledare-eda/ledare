"""The resistor-load preamplifier's pictures, its layout
(resistor_preamp_layout.py), are kept formatted, its pins reach the edges
that they are drawn to, a parent joins every port, the layout refuses the
tail ratio, finger counts and loads' strips that the picture isn't drawn
for, and draws other sizes. The tests of Ledare that use these pictures
are in ic/framework_tests.
"""

import textwrap
import unittest

from google.protobuf import text_format

from ic.blocks.resistor_preamp import resistor_preamp_parameters
from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_layout import (
    COLUMNS,
    ROUTING,
    draw_resistor_preamp,
    resistor_preamp_layout,
)
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import (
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


class ResistorPreampLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, COLUMNS):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_pins_reach_their_edges(self) -> None:
        # vdd and vss a strap each side over the cell's height; the outputs
        # from the loads to the top edge, where the schematic joins them, the
        # left one of outn and the right one of outp; the inputs and ibias
        # from the rows to the bottom edge, where it joins them, inn's on the
        # left, inp's on the right and ibias's on the axis. All m3.
        cell = resistor_preamp_layout.draw(params(), pdks.load(PDK)).cell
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
        # the outputs' near the top, ibias's, the shortest, at the bottom,
        # and the inputs' above it.
        pdk = pdks.load(PDK)
        enclosing = Layout(parent(params(), pdk), pdk)
        enclosing.instance("X", resistor_preamp_layout)
        for net in ("ibias", "inp", "inn", "outp", "outn", "vdd", "vss"):
            enclosing.connect(net)
        enclosing.finish()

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
        # length (the bias sweep's longer ones, whose tail rows are wider
        # than the quad) move contacts and rows, which the lowering places
        # the routing on; draw() finishes the cell, checking opens, shorts
        # and every device's terminals.
        pdk = pdks.load(PDK)
        for width, length in ((32, 2), (96, 3)):
            with self.subTest(width=width, length=length):
                p = params()
                p.input.w.CopyFrom(units.um(width))
                p.load_length.CopyFrom(units.um(length))
                cell = resistor_preamp_layout.draw(p, pdk).cell
                self.assertGreater(cell.bbox.width, 0)
        p = params()
        p.bias.w.CopyFrom(units.um(16))
        p.bias.l.CopyFrom(units.um(1))
        self.assertGreater(resistor_preamp_layout.draw(p, pdk).cell.bbox.width, 0)


if __name__ == "__main__":
    unittest.main()
