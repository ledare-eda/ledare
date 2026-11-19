"""Holds the expectation core's gradient sensitivities (ledare/spec/gradients.rs)
to what spec.py computed in Python before the crate did: its `hypot` to the
interpreter's own `math.hypot`, CPython's algorithm, bit for bit, on random
coordinates of every magnitude, subnormals, infinities and NaNs among them,
and of many; a `Sensitivity`'s worsts to `math.hypot`'s lengths and their
sum; and the cases in whose order a measurement's values reach the crate to
spec.py's, both gradient_cases.bzl's. A change of interpreter whose
`math.hypot` computes otherwise fails here, which the crate then follows."""

import math
import random
import struct
import unittest

from ledare.quantity.quantity import Quantity
from ledare.spec import _expectations, _gradient_cases
from ledare.spec.spec import Sensitivity

_SPECIAL = (
    0.0,
    -0.0,
    5e-324,
    2.2250738585072014e-308,
    2.225073858507201e-308,
    2.0**-1024,
    2.0**-1023,
    1.0,
    0.5,
    0.75,
    1.7976931348623157e308,
    2.0**1023,
    math.inf,
    -math.inf,
    math.nan,
)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


def _coordinate(rng: random.Random) -> float:
    """A coordinate of any magnitude: subnormal, normal of any exponent, an
    exact power of two, or a special value, of either sign."""
    kind = rng.random()
    if kind < 0.05:
        return rng.choice(_SPECIAL)
    if kind < 0.15:
        value = rng.randrange(1, 2**52) * 5e-324
    elif kind < 0.25:
        value = 2.0 ** rng.randrange(-1074, 1024)
    else:
        value = rng.uniform(1, 2) * 2.0 ** rng.randrange(-1074, 1024)
    return value if rng.random() < 0.5 else -value


class GradientsPythonTest(unittest.TestCase):
    def test_hypot_is_cpythons(self) -> None:
        rng = random.Random(6)
        for trial in range(60_000):
            # Mostly two, as a sensitivity's worsts take; else up to 40, past
            # the 16 that CPython keeps on its stack.
            n = 2 if trial % 2 else rng.randrange(0, 41)
            # Of one scale or of any: coordinates near each other in
            # magnitude make the summation's rounding show.
            if rng.random() < 0.5:
                scale = 2.0 ** rng.randrange(-1074, 1024)
                coordinates = [rng.uniform(-1, 1) * scale for _ in range(n)]
            else:
                coordinates = [_coordinate(rng) for _ in range(n)]
            self.assertEqual(
                _bits(_expectations.hypot(coordinates)),
                _bits(math.hypot(*coordinates)),
                coordinates,
            )

    def test_the_worsts_are_lengths_and_their_sum(self) -> None:
        rng = random.Random(7)
        for _ in range(20_000):
            figures = [rng.uniform(-1, 1) * 10 ** rng.uniform(-12, 3) for _ in range(4)]
            nmos_x, nmos_y, pmos_x, pmos_y = figures
            sensitivity = Sensitivity(
                *(Quantity(value=figure, unit="V/(V/m)") for figure in figures)
            )
            nmos = math.hypot(nmos_x, nmos_y)
            pmos = math.hypot(pmos_x, pmos_y)
            self.assertEqual(_bits(sensitivity.nmos.value), _bits(nmos))
            self.assertEqual(_bits(sensitivity.pmos.value), _bits(pmos))
            self.assertEqual(_bits(sensitivity.worst.value), _bits(nmos + pmos))
            self.assertEqual(sensitivity.worst.unit, "V/(V/m)")

    def test_the_cases_are_spec_pys(self) -> None:
        self.assertEqual(
            tuple(_expectations.gradient_cases()), _gradient_cases.GRADIENT_CASES
        )


if __name__ == "__main__":
    unittest.main()
