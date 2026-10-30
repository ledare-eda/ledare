"""The low-offset OTA's layout: its pictures are kept formatted, and it
draws every finger and its ports' pins on the layers that the picture
exports.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the low-offset OTA's picture are in ic/framework_tests.
"""

import textwrap
import unittest

from ic.blocks.ota import ota_low_offset_parameters
from ic.blocks.ota.ota_low_offset_layout import COLUMNS, ROUTING, ota_low_offset_layout
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks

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


if __name__ == "__main__":
    unittest.main()
