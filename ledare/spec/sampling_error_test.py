# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import math
import unittest

from ledare.quantity.quantity import Quantity
from ledare.spec import sampling_error
from ledare.spec.sampling_error import assert_mean, assert_sigma
from ledare.spec.spec import sigma

# Five samples of mean 0.1 and standard deviation 1, and as quantities, of
# which `sigma` is.
_SAMPLES = [0.1 + x for x in (-1.0, -1.0, 0.0, 1.0, 1.0)]
_QUANTITIES = [Quantity(value=x, unit="1") for x in _SAMPLES]


class SamplingErrorTest(unittest.TestCase):
    def test_the_confidence(self) -> None:
        self.assertEqual(sampling_error.CONFIDENCE, 0.999)

    def test_a_mean_is_held_within_students_t(self) -> None:
        """Of 5 samples, t's 99.95th percentile of 4 degrees is 8.6103."""
        half = 8.610302 / math.sqrt(5)
        assert_mean(_SAMPLES, 0.1 + 0.999 * half)
        assert_mean(_SAMPLES, 0.1 - 0.999 * half)
        for expected in (0.1 + 1.001 * half, 0.1 - 1.001 * half):
            with (
                self.subTest(expected=expected),
                self.assertRaisesRegex(
                    AssertionError,
                    r"^M: the mean of 5 samples, 0\.1, puts the population's "
                    r"between -3\.751 and 3\.951 at 99\.9%, which excludes",
                ),
            ):
                assert_mean(_SAMPLES, expected, msg="M")

    def test_a_sigma_is_held_within_the_chi_square(self) -> None:
        """Of 5 samples, the chi-square's 0.05th and 99.95th percentiles of
        4 degrees are 0.063922 and 19.997; a multiple of the estimate
        scales the interval."""
        low, high = math.sqrt(4 / 19.997355), math.sqrt(4 / 0.0639220)
        spread = sigma(_QUANTITIES)
        for expected in (1.001 * low, 0.999 * high):
            assert_sigma(spread, expected)
            assert_sigma(3 * spread, 3 * expected)
        for expected in (0.999 * low, 1.001 * high):
            with (
                self.subTest(expected=expected),
                self.assertRaisesRegex(
                    AssertionError,
                    r"^the standard deviation of 5 samples, 1, puts the "
                    r"population's between 0\.4472 and 7\.911 at 99\.9%",
                ),
            ):
                assert_sigma(spread, expected)

    def test_two_sigmas_are_held_within_the_f_distribution(self) -> None:
        """Against another estimate of 10 samples, the ratio of the
        populations' lies between the estimates' over the square roots
        of F's 99.95th and 0.05th percentiles of 4 and 9 degrees, 15.106
        and 0.014502."""
        spread = sigma(_QUANTITIES)
        low, high = 1 / math.sqrt(15.105957), 1 / math.sqrt(0.0145022)
        for other in (1.001 * low, 0.999 * high):
            assert_sigma(spread, other, of=10)
        for other in (0.999 * low, 1.001 * high):
            with (
                self.subTest(other=other),
                self.assertRaisesRegex(
                    AssertionError,
                    r"^the standard deviations of 5 samples, 1, and of 10, .*, "
                    r"put their populations' ratio between .* at 99\.9%, which "
                    r"excludes 1$",
                ),
            ):
                assert_sigma(spread, other, of=10)

    def test_too_few_samples(self) -> None:
        with self.assertRaises(ValueError):
            assert_mean([1.0], 1.0)
        for expected, of in ((1.0, 1), (0.0, 10)):
            with self.subTest(of=of), self.assertRaises(ValueError):
                assert_sigma(sigma(_QUANTITIES), expected, of=of)


if __name__ == "__main__":
    unittest.main()
