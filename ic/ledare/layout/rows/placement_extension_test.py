"""The rows' placement in Rust, ic.ledare.layout.rows._placement
(placement_extension.rs), imported as a layout's program would import it,
beside the layout's core (ic.ledare.layout._core), before any stage moves:
names cross it both ways."""

import sys
import unittest

from ic.ledare.layout import _core
from ic.ledare.layout.rows import _placement


class PlacementExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(
            _placement.__file__.endswith("ic/ledare/layout/rows/_placement.so")
        )

    def test_names_cross_both_ways(self) -> None:
        names = ("M1", "tail", "Mµ", "")
        self.assertEqual(_placement.echo(names), list(names))
        self.assertEqual(_placement.echo([]), [])

    def test_both_extensions_run_in_one_process(self) -> None:
        """Each is a library of its own, and no Rust value crosses between
        them."""
        self.assertEqual(_core.node_layers(), ["diff", "tap", "poly"])
        self.assertEqual(_placement.echo(["M1"]), ["M1"])
        self.assertIn("ic.ledare.layout._core", sys.modules)
        self.assertIn("ic.ledare.layout.rows._placement", sys.modules)


if __name__ == "__main__":
    unittest.main()
