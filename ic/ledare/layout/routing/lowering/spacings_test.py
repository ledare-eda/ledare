"""A spacing's reasons name it by its label, which its client gives, else
``spacing <name>`` (decisions/authored_routing.md, "A client labels its
orders, spacings and widths by a field, `label`, ..."); and a metal's drawn
space, refused where the rules would compute it past 64 bits."""

from __future__ import annotations

import unittest

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.graph import Spacing
from ic.ledare.layout.routing.lowering.spacings import Asked, spaces_asked
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk


class LabelTest(unittest.TestCase):
    def test_a_spacing_is_named_by_its_label_else_by_its_name(self) -> None:
        tech = Tech(pdks.load("gf180mcuD"))
        for spacing, by in (
            (Spacing("apart", ("a",), ("b",), 2, label="a's from b's"), "a's from b's"),
            (Spacing("apart", ("a",), ("b",), 2), "spacing apart"),
            # A name spelled as a picture's statement, with no label, is a
            # name all the same.
            (
                Spacing("spacing(a, b, times=2)", ("a",), ("b",), 2),
                "spacing spacing(a, b, times=2)",
            ),
        ):
            with self.subTest(spacing=spacing):
                found = spaces_asked(tech, (spacing,)).get((frozenset("ab"), "m2"))
                assert found is not None
                self.assertEqual(found.by, by)


# gf180mcuD's m2 least spacing at the most whose drawn space, relaxed by its
# 10%, the rules compute in 64 bits: its hundredths and the 99 that rounds
# them up just within them.
HELD = (2**63 - 1 - 99) // 10


class DrawnSpaceTest(unittest.TestCase):
    def _asked(self, pdk: str, space: int) -> Asked:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdks.load(pdk).descriptor)
        (m2,) = (layer for layer in descriptor.layout.layers if layer.name == "m2")
        m2.min_space_nm = space
        return spaces_asked(Tech(Pdk(descriptor)), ())

    def test_a_drawn_space_past_64_bits_is_refused(self) -> None:
        # At the most, m2's drawn space computed; a nm past it, where the
        # rules raised OverflowError, refused; and on sky130A, which gives
        # no relaxed space, no drawn space at all.
        self.assertEqual(
            self._asked("gf180mcuD", HELD).drawn["m2"], 1014570924054025330
        )
        with self.assertRaises(LayoutError) as raised:
            self._asked("gf180mcuD", HELD + 1)
        self.assertEqual(
            str(raised.exception),
            "m2's least spacing, 9.22337e+14 um, relaxed by 10% to Ledare's drawn "
            "space, is past the 64 bits of a layout's lengths",
        )
        self.assertEqual(self._asked("sky130A", HELD + 1).drawn, {})


if __name__ == "__main__":
    unittest.main()
