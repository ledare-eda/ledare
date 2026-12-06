# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A card's value is read as ledare/circuit/cards.rs reads it."""

import unittest

from ledare.circuit import cards


class NumberTest(unittest.TestCase):
    def test_a_number_is_read_in_its_scale(self) -> None:
        self.assertEqual(cards.number("5"), 5.0)
        self.assertEqual(cards.number("2f"), 2.0 * 1e-15)
        self.assertEqual(cards.number("1.5e+3p", -12), 1.5e3 * 1e0)
        self.assertEqual(cards.number("93.59999f"), 93.59999 * 1e-15)
        self.assertEqual(cards.number("2n"), 2.0 * 1e-9)
        self.assertEqual(cards.number("8u"), 8.0 * 1e-6)
        self.assertEqual(cards.number("3m"), 3.0 * 1e-3)

    def test_what_isnt_a_number_is_refused(self) -> None:
        for refused in [
            "",
            "x",
            "1.",
            "1e5",
            "-1",
            "1k",
            "1meg",
            "1a",
            "1e+123",
            "1234567890123456789012",
            "٥",
        ]:
            with self.subTest(refused=refused):
                with self.assertRaisesRegex(cards.NotANumber, "isn't a number"):
                    cards.number(refused)


if __name__ == "__main__":
    unittest.main()
