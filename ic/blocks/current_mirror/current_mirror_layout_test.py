"""Odd-finger routing and diagnostics for an invalid output split."""

import unittest

from ic.blocks.current_mirror.current_mirror_layout import current_mirror_layout
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.layout import LayoutError
from ic.ledare.pdk import pdk as pdks


class MirrorLayoutTest(unittest.TestCase):
    def test_odd_fingers_connect_every_gate_bar(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for count in (1, 3):
                with self.subTest(pdk=pdk_name, fingers=count):
                    p = CurrentMirrorParams(fingers=count, ratio=2)
                    p.w.um = 4 if count == 1 else 3.6
                    p.l.um = 1
                    # draw() finishes the layout, checking that every gate bar
                    # connects. Odd groups have more than the nominal row's one.
                    native = current_mirror_layout.draw(p, pdk).native_rows
                    assert native is not None
                    devices = native.row(native.rows[0].declaration)
                    self.assertGreater(len(devices.sources("iin", kind="gate")), 1)

    def test_unsplittable_output_has_named_error(self) -> None:
        p = CurrentMirrorParams(fingers=1, ratio=1)
        p.w.um = 4
        p.l.um = 1
        for pdk in ("gf180mcuD", "sky130A"):
            with self.assertRaisesRegex(LayoutError, "M2.*can't be split evenly"):
                current_mirror_layout(p, pdks.load(pdk))


if __name__ == "__main__":
    unittest.main()
