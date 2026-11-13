"""A width's reasons name it by its label, which its client gives, else
``width <name>`` (decisions/authored_routing.md, "A client labels its
orders, spacings and widths by a field, `label`, ...")."""

from __future__ import annotations

import unittest

from ic.ledare.layout.routing.graph import Width
from ic.ledare.layout.routing.lowering.widths import named


class LabelTest(unittest.TestCase):
    def test_a_width_is_named_by_its_label_else_by_its_name(self) -> None:
        for width, said in (
            (Width("wide", ("a",), 1000, label="a at 1 um"), "a at 1 um"),
            (Width("wide", ("a",), 1000), "width wide"),
            # A name spelled as a picture's statement, with no label, is a
            # name all the same.
            (Width("width(a, 1000)", ("a",), 1000), "width width(a, 1000)"),
        ):
            with self.subTest(width=width):
                self.assertEqual(named((width,), "a"), said)


if __name__ == "__main__":
    unittest.main()
