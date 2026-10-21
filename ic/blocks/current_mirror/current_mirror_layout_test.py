"""Complete native routing across parity, drain-contact count, size and ratio."""

import unittest
from unittest.mock import patch

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import (
    current_mirror_layout,
    draw_mirror,
)
from ic.blocks.current_mirror.layout_cases import CASES, params
from ic.ledare.layout import fingers
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.pdk import pdk as pdks


class MirrorLayoutTest(unittest.TestCase):
    def test_variants_use_authored_routing_and_keep_every_finger(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, w, l, count, ratio in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    p = params(w, l, count, ratio)
                    with patch(
                        "ic.ledare.layout.layout.Layout.rows",
                        side_effect=AssertionError("automatic routing called"),
                    ):
                        drawn = current_mirror_layout.draw(p, pdk)
                    self.assertEqual(drawn.drawn, {"M1": count, "M2": count * ratio})
                    self.assertEqual(
                        len(
                            fingers.fingers(drawn.cell, current_mirror(p, pdk).package)
                        ),
                        count * (ratio + 1),
                    )
                    self.assertEqual(
                        {p.net for p in drawn.cell.pins}, {"iin", "iout", "vss"}
                    )
                    self.assertFalse(drawn.plans)

    def test_unsplittable_output_has_named_error(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.assertRaisesRegex(LayoutError, "M2.*can't be split evenly"):
                current_mirror_layout(params(4000, 1000, 1, 1), pdks.load(pdk))

    def test_separate_dummy_gates_have_named_error(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for count, ratio in ((1, 2), (3, 2), (2, 1), (2, 3)):
                with self.subTest(pdk=pdk_name, fingers=count, ratio=ratio):
                    block = current_mirror(
                        params(count * 1200, 1000, count, ratio), pdk
                    )
                    with self.assertRaisesRegex(
                        LayoutError, "separate dummy gate contacts"
                    ):
                        draw_mirror(Layout(block, pdk), dummies=1)


if __name__ == "__main__":
    unittest.main()
