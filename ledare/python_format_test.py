# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests python_format.rs's formats of a float against Python itself, as
the Rust that takes the place of a check's Python writes its words with
them: "g", ".{precision}g" at each precision that Ledare's words take and
beyond, and a float as Ledare's literal (literals.rs), which Python's `repr`
spells alike, of a seeded corpus of thousands of doubles of every
magnitude, the subnormals among them, of the decimal ties that a format
rounds at, of the bounds where "g" changes form, and of -0.0, the
infinities and NaN."""

from __future__ import annotations

import math
import random
import struct
import unittest

from ledare import _python_format


def _corpus() -> list[float]:
    """Doubles that test a format's rounding and its form, seeded."""
    rng = random.Random(16)
    found = [
        0.0,
        -0.0,
        math.inf,
        -math.inf,
        math.nan,
        1e16,
        1e-5,
        1e-4,
        9.9995e-5,
        0.0001,
        999999.5,
        1e6,
        123456.5,
        2.5,
        0.125,
        1.0005,
        3.3,
        1.62,
        2.97,
        5e-324,
        2.2250738585072014e-308,
        1.7976931348623157e308,
        2227192530308166.25,
    ]
    # Every magnitude, bit patterns at random.
    for _ in range(3000):
        found.append(struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0])
    # Subnormals.
    found += [
        struct.unpack("<d", struct.pack("<Q", rng.getrandbits(52)))[0]
        for _ in range(300)
    ]
    # Decimal ties at each precision: d.ddd5 times a power of ten, which
    # a double holds exactly only where it's a sum of powers of two.
    for _ in range(1500):
        digits = rng.randint(1, 8)
        mantissa = rng.randint(10 ** (digits - 1), 10**digits - 1)
        found.append(
            float(f"{mantissa}5e{rng.randint(-12, 12)}")
            * (1.0 if rng.random() < 0.5 else -1.0)
        )
    # Values about the bounds where "g" changes form.
    for bound in (1e-4, 1e-5, 1e4, 1e5, 1e6, 1e16, 1e17):
        for k in range(-20, 21):
            found.append(math.nextafter(bound, math.inf) if k > 0 else bound)
            found.append(bound * (1 + k * 1e-7))
    return found


class FormatTest(unittest.TestCase):
    def test_as_python_writes_each(self) -> None:
        """Each double of the corpus as Python's "g", each ".{n}g" from 1
        to 17, and `repr` write it, the last as Ledare's words spell it."""
        corpus = _corpus()
        self.assertGreater(len(corpus), 4000)
        for value in corpus:
            with self.subTest(value=repr(value)):
                self.assertEqual(_python_format.format_g(value), f"{value:g}")
                for precision in range(1, 18):
                    self.assertEqual(
                        _python_format.format_general(value, precision),
                        f"{value:.{precision}g}",
                    )
                self.assertEqual(_python_format.float(value), repr(value))
        # A precision of 0 writes one digit, as Python's does.
        self.assertEqual(_python_format.format_general(2.5, 0), f"{2.5:.0g}")


if __name__ == "__main__":
    unittest.main()
