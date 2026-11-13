"""A spacing's reasons name it by its label, which its client gives, else
``spacing <name>`` (decisions/authored_routing.md, "A client labels its
orders, spacings and widths by a field, `label`, ...")."""

from __future__ import annotations

import unittest

from ic.ledare.layout.routing.graph import Spacing
from ic.ledare.layout.routing.lowering.spacings import spaces_asked
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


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


if __name__ == "__main__":
    unittest.main()
