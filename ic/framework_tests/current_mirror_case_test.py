"""Integration of authored routing with native placement and Layout.finish,
on the current mirror and its m3 variant: nothing automatic draws them, the
m3 variant moves only the output's collector, the picture joins every gate
bar of odd finger counts, and native placement names an output that its
places can't split evenly."""

from __future__ import annotations

import unittest
from unittest.mock import patch

from ic.blocks.current_mirror.current_mirror_layout import (
    ROUTING,
    current_mirror_layout,
)
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.framework_tests import current_mirror_case
from ic.framework_tests.current_mirror_case import ROUTING_M3
from ic.ledare import built
from ic.ledare.layout.layout import LayoutError
from ic.ledare.pdk import pdk as pdks

PDKS = ("gf180mcuD", "sky130A")

# The block's parameters on each PDK, which BUILD passes.
_PARAMETER_FILES = built.parameter_files()


class CurrentMirrorCaseTest(unittest.TestCase):
    def test_complete_routing_without_automatic_routing(self) -> None:
        for pdk in PDKS:
            for layer in current_mirror_case.LAYERS:
                with self.subTest(pdk=pdk, layer=layer):
                    with (
                        patch(
                            "ic.ledare.layout.rows.generating.complete",
                            side_effect=AssertionError("automatic completion called"),
                        ),
                        patch(
                            "ic.ledare.layout.rows.drawing.draw",
                            side_effect=AssertionError("automatic drawing called"),
                        ),
                        patch(
                            "ic.ledare.layout.rows.routing.routed",
                            side_effect=AssertionError("automatic routing called"),
                        ),
                    ):
                        case = current_mirror_case.build(
                            pdks.load(pdk),
                            current_mirror_case.params(_PARAMETER_FILES, pdk),
                            layer=layer,
                        )
                    self.assertEqual(case.native.fingers, {"M1": 2, "M2": 4})
                    self.assertEqual(
                        {p.net for p in case.cell.pins}, {"iin", "iout", "vss"}
                    )
                    self.assertFalse(case.cell.dummies)
                    self.assertFalse(
                        any(
                            s.layer in ("m2", "m3", "via1", "via2")
                            for s in case.native.shapes
                        )
                    )

    def test_the_m3_variant_moves_only_the_output_collector(self) -> None:
        # The variant is the block's picture with its m2 runs on m3: if the
        # block's picture stopped drawing the collector with them, or drew
        # another net's run with them, the variant would draw something
        # else than it says.
        self.assertNotEqual(ROUTING_M3, ROUTING)
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = current_mirror_case.params(_PARAMETER_FILES, pdk_name)
                m2 = current_mirror_case.build(pdk, p, layer="m2").cell
                m3 = current_mirror_case.build(pdk, p, layer="m3").cell
                self.assertIn(("iout", "m2"), {(s.net, s.layer) for s in m2.shapes})
                self.assertNotIn("m3", {s.layer for s in m2.shapes})
                self.assertEqual(
                    {s.net for s in m3.shapes if s.layer == "m3"}, {"iout"}
                )

    def test_odd_fingers_connect_every_gate_bar(self) -> None:
        # The picture's diode connection (`iin.sd+g`) joins every gate bar
        # of the row, which odd finger groups have more than one of.
        for pdk_name in PDKS:
            pdk = pdks.load(pdk_name)
            for count in (1, 3):
                with self.subTest(pdk=pdk_name, fingers=count):
                    p = CurrentMirrorParameters(fingers=count, ratio=2)
                    p.w.um = 4 if count == 1 else 3.6
                    p.l.um = 1
                    # draw() finishes the layout, checking that every gate bar
                    # connects. Odd groups have more than the nominal row's one.
                    native = current_mirror_layout.draw(p, pdk).native_rows
                    assert native is not None
                    devices = native.row(native.rows[0].declaration)
                    self.assertGreater(len(devices.sources("iin", kind="gate")), 1)

    def test_unsplittable_output_has_named_error(self) -> None:
        p = CurrentMirrorParameters(fingers=1, ratio=1)
        p.w.um = 4
        p.l.um = 1
        for pdk in PDKS:
            with self.assertRaisesRegex(LayoutError, "M2.*can't be split evenly"):
                current_mirror_layout(p, pdks.load(pdk))


if __name__ == "__main__":
    unittest.main()
