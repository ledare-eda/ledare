"""The bank's layout: its picture is kept formatted, it draws every finger
and a pin of each port, on both PDKs, and it refuses other than four
reference fingers.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the bank's picture are in ic/framework_tests.
"""

import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    ROUTING,
    mirror_bank_layout,
    place_bank,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare import parameters
from ic.ledare.layout import fingers
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> MirrorBankParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/mirror_bank/parameters/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), MirrorBankParameters)


class BankLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        # outa's and outb's pins are their crossing tracks, the others'
        # lengths of their columns right of the array.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                drawn = mirror_bank_layout.draw(params(name), pdks.load(name))
                self.assertEqual(drawn.drawn, dict(M0=4, M1=4, M2=4, M3=8, M4=16))
                found = fingers.fingers(drawn.cell, drawn.schematic.package)
                self.assertEqual(len(found), 48)
                self.assertEqual(sum(f.dummy for f in found), 12)
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in drawn.cell.pins},
                    {
                        ("outa", "m2"),
                        ("outb", "m2"),
                        ("ibias", "m3"),
                        ("vss", "m3"),
                        ("outc", "m3"),
                        ("outd", "m3"),
                    },
                )

    def test_refuses_other_than_four_reference_fingers(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdks.load(name)
                p = params(name)
                p.unit.fingers = 4
                layout = Layout(mirror_bank(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "four reference fingers"):
                    place_bank(p, layout)
                self.assertIsNone(layout.native_rows)


if __name__ == "__main__":
    unittest.main()
