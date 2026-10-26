"""The OTA's layout: its picture is kept formatted, and it draws every
finger and its ports' pins on the layers that a parent joins.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the OTA's picture are in ic/framework_tests.
"""

import textwrap
import unittest

from ic.blocks.ota import ota_parameters
from ic.blocks.ota.ota_layout import ROUTING, ota_layout
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks

PDKS = ota_parameters.PROCESSES


def params(name: str) -> OtaParameters:
    return ota_parameters.parameters(name)


class OtaLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                drawn = ota_layout.draw(params(name), pdks.load(name))
                native = drawn.native_rows
                assert native is not None
                self.assertEqual(
                    native.fingers,
                    {"M1": 6, "M2": 6, "M3": 4, "M4": 4, "M5": 4, "M6": 2},
                )
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in drawn.cell.pins},
                    {
                        ("inp", "m2"),
                        ("inn", "m2"),
                        ("out", "m3"),
                        ("ibias", "m1"),
                        ("vdd", "m1"),
                        ("vss", "m1"),
                    },
                )


if __name__ == "__main__":
    unittest.main()
