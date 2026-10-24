"""Integration of authored routing with native placement and Layout.finish."""

from __future__ import annotations

import unittest
from unittest.mock import patch

from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing import mirror_case
from ic.ledare.pdk import pdk as pdks


class MirrorCaseTest(unittest.TestCase):
    def test_separate_dummy_gates_have_named_error(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for count, ratio in ((1, 2), (3, 2), (2, 1), (2, 3)):
                with self.subTest(pdk=pdk_name, fingers=count, ratio=ratio):
                    params = mirror_case.Params(
                        width_nm=count * 1200, fingers=count, ratio=ratio
                    )
                    block = mirror_case.schematic(params, pdk)
                    with self.assertRaisesRegex(
                        LayoutError, "separate dummy gate contacts"
                    ):
                        mirror_case.place_mirror(Layout(block, pdk), dummies=1)

    def test_complete_routing_without_automatic_routing(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            for layer in ("m2", "m3"):
                for dummies in (0, 1):
                    with self.subTest(pdk=pdk, layer=layer, dummies=dummies):
                        with (
                            patch(
                                "ic.ledare.layout.rows.generating.complete",
                                side_effect=AssertionError(
                                    "automatic completion called"
                                ),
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
                            case = mirror_case.build(
                                pdks.load(pdk), layer=layer, dummies=dummies
                            )
                        self.assertEqual(case.native.fingers, {"M1": 2, "M2": 4})
                        self.assertEqual(
                            {p.net for p in case.cell.pins}, {"iin", "iout", "vss"}
                        )
                        self.assertEqual(
                            sum(d.mosfet.fingers for d in case.cell.dummies),
                            2 * dummies,
                        )
                        self.assertFalse(
                            any(
                                s.layer in ("m2", "m3", "via1", "via2")
                                for s in case.native.shapes
                            )
                        )


if __name__ == "__main__":
    unittest.main()
