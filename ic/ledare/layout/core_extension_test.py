"""The layout's core in Rust, ic.ledare.layout._core (core_extension.rs),
imported as a layout's program would import it, before any piece moves:
lengths cross it both ways."""

import unittest

from ic.ledare.layout import _core


class CoreExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_core.__file__.endswith("ic/ledare/layout/_core.so"))

    def test_lengths_cross_both_ways(self) -> None:
        lengths = (0, 280, -560, 2**63 - 1, -(2**63))
        self.assertEqual(_core.echo(lengths), list(lengths))
        self.assertEqual(_core.echo([]), [])

    def test_a_length_past_64_bits_is_refused(self) -> None:
        with self.assertRaises(OverflowError):
            _core.echo([2**63])


if __name__ == "__main__":
    unittest.main()
