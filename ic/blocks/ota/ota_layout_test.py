"""The OTA's layout: its picture is kept formatted, it draws every finger
and its ports' pins on the layers that a parent joins, and it refuses gaps
that don't place and the low-offset OTA's quads' settings.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the OTA's picture are in ic/framework_tests.
"""

import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import GAPS_NM, ROUTING, ota_layout, place_ota
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks

PDKS = ("gf180mcuD", "sky130A")


def params(name: str) -> OtaParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/ota/parameters/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), OtaParameters)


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

    def test_gaps(self) -> None:
        # The default gaps stated draw as unset; gaps that don't place are
        # refused before anything is drawn.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        stated = params(pdk.name)
        stated.routing_gaps_nm.extend(GAPS_NM)
        self.assertEqual(ota_layout(stated, pdk).proto(), ota_layout(p, pdk).proto())
        for gaps in ((600, 1000, 1200), (600, -1, 1200, 600)):
            with self.subTest(gaps=gaps):
                p = params(pdk.name)
                p.routing_gaps_nm.extend(gaps)
                with self.assertRaisesRegex(LayoutError, "gap"):
                    ota_layout(p, pdk)
                target = Layout(ota(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "gap"):
                    place_ota(target, p.routing_gaps_nm)
                self.assertFalse(target.cell.shapes)

    def test_refuses_the_quads_columns_clear(self) -> None:
        # The low-offset OTA's settings, which this layout doesn't read:
        # CLEAR is an error that names the parameter, and ANY draws as unset.
        pdk = pdks.load("gf180mcuD")
        p = params(pdk.name)
        descriptor = p.DESCRIPTOR
        assert descriptor is not None
        for field in ("pair_columns", "load_columns"):
            enum = descriptor.fields_by_name[field].enum_type
            assert enum is not None
            with self.subTest(field):
                any_ = params(pdk.name)
                setattr(any_, field, enum.values_by_name["ANY"].number)
                self.assertEqual(
                    ota_layout(any_, pdk).proto(), ota_layout(p, pdk).proto()
                )
                clear = params(pdk.name)
                setattr(clear, field, enum.values_by_name["CLEAR"].number)
                with self.assertRaisesRegex(
                    LayoutError, f"^{field} is CLEAR, which only the low-offset"
                ):
                    ota_layout(clear, pdk)


if __name__ == "__main__":
    unittest.main()
