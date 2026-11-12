"""The double tail's pictures, its layout (double_tail_layout.py), are kept
formatted, and the dummy switches' crossing is FEEDBACK made wider; the
layout draws a pin of each port on both PDKs; a variant that clears the
dummy switches draws, from the pictures and from the authored
construction, with the single cuts that the parameter files say it states;
and the dummy switches draw at ratios of their own. The authored
construction's other tests are double_tail_authored_layout_test.py's, and
the tests of Ledare that use these pictures are in ic/framework_tests.
"""

import textwrap
import unittest

from ic.blocks.double_tail import (
    double_tail_authored_parameters,
    double_tail_parameters,
)
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_layout import (
    FEEDBACK,
    FEEDBACK_DUMMY_SWITCHES,
    INPUT,
    INPUT_DUMMY_SWITCHES,
    LATCH,
    LATCH_DUMMY_SWITCHES,
    double_tail_layout,
    draw_double_tail,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import editing, parse
from ic.ledare.pdk import pdk as pdks

# Of the parameter files' statements of single cuts, the nets of those
# that a variant without the dummy switches keeps, as the files say: the
# others are of the dummy switches' terminals and of the vias that only
# their pictures draw.
PLAIN_SINGLE_CUTS = {
    "gf180mcuD": {"outn", "outp", "tail2"},
    "sky130A": {"outn", "outp", "tail1"},
}


def params(name: str) -> DoubleTailParameters:
    return double_tail_parameters.parameters(name)


def plain(p: DoubleTailParameters, pdk_name: str) -> DoubleTailParameters:
    """`p` without the dummy switches, keeping the single cuts that the
    plain pictures need."""
    p.ClearField("dummy_switches")
    kept = [s for s in p.single_cuts if set(s.nets) <= PLAIN_SINGLE_CUTS[pdk_name]]
    del p.single_cuts[:]
    p.single_cuts.extend(kept)
    return p


def width_nm(device: circuit_pb2.Mosfet) -> int:
    return device.finger_width_nm * device.fingers * max(device.multiplier, 1)


class DoubleTailLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text, horizontal in (
            (LATCH, "m2"),
            (INPUT, "m2"),
            (FEEDBACK, "m4"),
            (LATCH_DUMMY_SWITCHES, "m2"),
            (INPUT_DUMMY_SWITCHES, "m2"),
            (FEEDBACK_DUMMY_SWITCHES, "m4"),
        ):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text, horizontal=horizontal).formatted(), source)

    def test_the_dummy_switches_crossing_is_feedback_made_wider(self) -> None:
        # The stages with the dummy switches are 14 columns wider, so their
        # crossing is FEEDBACK with seven columns between O and T and seven
        # between U and Q. One crossing for both, the plain stages widened
        # to it, draws the same plain layouts, but renames the orders that
        # draw completes, and so changes their goldens.
        narrowed = FEEDBACK_DUMMY_SWITCHES
        for first in (20, 90):
            narrowed = editing.delete_columns(
                narrowed, first, 7, horizontal="m4", vertical="m3"
            )
        self.assertEqual(narrowed.strip("\n"), FEEDBACK.strip("\n"))

    def test_draws_a_pin_of_each_port(self) -> None:
        for pdk_name in double_tail_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                draw_double_tail(params(pdk_name), layout)
                self.assertEqual(
                    {p.net for p in layout.finish().pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )

    def test_draws_without_the_dummy_switches(self) -> None:
        # Through the block's layout, as a sweep's variant draws it: the
        # pictures, at the cells that the layout drew before the dummy
        # switches, and the authored construction, with the variant
        # double_tail_authored's single cuts. The pictures' area on
        # gf180mcuD is at G13's relaxed spaces, with the rooms that the
        # pads' line ends stand along their lines, and with the orders that
        # the lowering completes keeping their objects' own shapes apart
        # alone (267.09 um^2 before).
        areas = {"gf180mcuD": 260.94, "sky130A": 166.67}
        for pdk_name in double_tail_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            with self.subTest(pdk=pdk_name, routing="pictures"):
                p = plain(params(pdk_name), pdk_name)
                box = double_tail_layout.draw(p, pdk).cell.bbox
                self.assertAlmostEqual(
                    box.width * box.height / 1e6, areas[pdk_name], places=2
                )
            with self.subTest(pdk=pdk_name, routing="authored"):
                p = double_tail_authored_parameters.parameters(pdk_name)
                p.ClearField("dummy_switches")
                double_tail_layout.draw(p, pdk)

    def test_sizes_each_dummy_switch_at_its_own_ratio(self) -> None:
        # MD11 a quarter of M11, MD3 and MD4 half of M3 and M4. Of the
        # schematic: drawn, this MD11's clk column crosses M1's gates by
        # more than MP.10's 1 %, as some size variants' do
        # (//ic/framework_tests:double_tail_size_variants_golden).
        pdk = pdks.load("sky130A")
        p = params("sky130A")
        p.dummy_switches.tail2.denominator = 4
        schematic = double_tail(p, pdk)
        devices = {
            device.name: device.mosfet
            for module in schematic.package.modules
            for device in module.netlist.devices
            if device.HasField("mosfet")
        }
        self.assertEqual(4 * width_nm(devices["MD11"]), width_nm(devices["M11"]))
        for dummy, switch in (("MD3", "M3"), ("MD4", "M4")):
            self.assertEqual(2 * width_nm(devices[dummy]), width_nm(devices[switch]))


if __name__ == "__main__":
    unittest.main()
