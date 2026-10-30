"""The low-offset OTA's layout: its pictures are kept formatted, it draws
every finger and its ports' pins on the layers that the picture exports,
and on sky130A the rows draw it with every diffusion within 6 um of its
taps.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the low-offset OTA's picture are in ic/framework_tests.
"""

import textwrap
import unittest

from ic.blocks.ota import ota_low_offset_parameters
from ic.blocks.ota.ota_low_offset_layout import COLUMNS, ROUTING, ota_low_offset_layout
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2

PDKS = ota_low_offset_parameters.PROCESSES


def params(name: str) -> OtaParameters:
    return ota_low_offset_parameters.parameters(name)


class OtaLowOffsetLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, COLUMNS):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        # Each pin is a piece of the routing: out's on its m3 column between
        # the load and the pair, the inputs' on theirs beside the pair's
        # upper row, inp's left of the axis and inn's right of it, as in
        # the base OTA, and ibias's and the supplies' on their m1 straps.
        fingers = {
            "gf180mcuD": {"M1": 8, "M2": 8, "M3": 4, "M4": 4, "M5": 4, "M6": 2},
            "sky130A": {"M1": 16, "M2": 16, "M3": 16, "M4": 16, "M5": 4, "M6": 2},
        }
        for name in PDKS:
            with self.subTest(pdk=name):
                drawn = ota_low_offset_layout.draw(params(name), pdks.load(name))
                native = drawn.native_rows
                assert native is not None
                self.assertEqual(native.fingers, fingers[name])
                cell = drawn.cell
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in cell.pins},
                    {
                        ("inp", "m3"),
                        ("inn", "m3"),
                        ("out", "m3"),
                        ("ibias", "m1"),
                        ("vdd", "m1"),
                        ("vss", "m1"),
                    },
                )
                (inp,) = (p for p in cell.pins if p.net == "inp")
                (inn,) = (p for p in cell.pins if p.net == "inn")
                self.assertLess(inp.rect.x1, 0)
                self.assertGreater(inn.rect.x0, 0)

    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # sky130A holds its blocks to 6 um, SkyWater's tap distance where the
        # chip doesn't mark them low tap density (proposals/signoff.md,
        # decision 4), which its descriptor gives from step 5c of that
        # proposal, and the sign-off test then holds the cell to; until
        # then it gives Magic's 15 um. So this draws the layout with a copy
        # of the descriptor at 6 um, as the rows and the lowering will hold
        # it then, and measures the cell as the sign-off check will: the
        # same cell as at 15 um, so that 5c moves nothing, and every
        # diffusion within 6 um.
        pdk = pdks.load("sky130A")
        six = pdk_pb2.Pdk()
        six.CopyFrom(pdk.descriptor)
        for rule in six.signoff.tap_distance.limits.rules:
            for step in rule.steps:
                step.distance_nm = 6000
        at_six = pdks.Pdk(six)
        drawn = ota_low_offset_layout.draw(params("sky130A"), at_six)
        self.assertEqual(
            drawn.cell.fingerprint(),
            ota_low_offset_layout.draw(params("sky130A"), pdk).cell.fingerprint(),
        )
        found = tap_distance.findings(drawn.cell, drawn.schematic.package, Tech(at_six))
        self.assertTrue(found)
        for finding in found:
            with self.subTest(item=finding.item):
                self.assertEqual(finding.limit, 6)
                self.assertLessEqual(
                    finding.value,
                    6,
                    f"{finding.item}'s diffusion is {finding.value:.3f} um from "
                    f"its taps at ({finding.x_um:g}, {finding.y_um:g}) um",
                )


if __name__ == "__main__":
    unittest.main()
