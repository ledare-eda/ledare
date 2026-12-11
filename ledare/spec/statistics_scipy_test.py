# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the expectation core's statistics of Monte Carlo samples to numpy's
and scipy's, as spec.py computed them before the crate did
(ledare/spec/statistics.rs, quantiles.rs): `sigma` and `mean` bit for bit,
of random samples of every number that a spec or a test takes, of many
sizes and magnitudes and in several units, and the quantiles that the crate
compiles in, scipy's, at every number of degrees that it holds. A test of
its own, which alone carries scipy (decisions/specs.md, "A statistic of
Monte Carlo samples is checked by its one-sided 95 % confidence bound,
..."). And the geometric statistics, which no Python spec computes, through
the extension alone, to numpy's logarithms and scipy's t and chi-square
computed apart (decisions/specs.md, "A geometric statistic is the mean or
the standard deviation of its samples' logarithms, ...")."""

import math
import random
import struct
import unittest
from collections.abc import Sequence

import numpy as np
from scipy import special

from ledare.quantity import quantity as quantities
from ledare.quantity.quantity import Quantity
from ledare.spec import _expectations, spec

# The numbers of samples of the specs' and the tests' statistics: the
# blocks' Monte Carlo tests', the symmetry test's calibration's, the
# estimates' fixtures', and the tests' that call `sigma` and `mean`, up to
# mismatch_test's 4000; and numpy's buffer, 8192, either side.
_SAMPLES = sorted(
    set(range(2, 130))
    | {136, 176, 200, 256, 1000, 2000, 4000, 8191, 8192, 8193, 9999}
    | {_expectations.MOST_SAMPLES}
)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


def _sigma(values: Sequence[float]) -> tuple[float, float, float]:
    """`spec.sigma`'s figures as spec.py computed them with numpy and
    scipy: np.std of ddof 1, bounded by chdtri of n - 1 degrees."""
    array = np.asarray(values, dtype=np.float64)
    n = array.size
    s = float(np.std(array, ddof=1))
    tail = 1 - spec.CONFIDENCE
    high = float(special.chdtri(n - 1, tail))
    low = float(special.chdtri(n - 1, 1 - tail))
    return (s, s * math.sqrt((n - 1) / high), s * math.sqrt((n - 1) / low))


def _mean(values: Sequence[float]) -> tuple[float, float, float]:
    """`spec.mean`'s figures as spec.py computed them: np.mean, plus or
    minus stdtrit's t of n - 1 degrees, times np.std of ddof 1, over the
    square root of n."""
    array = np.asarray(values, dtype=np.float64)
    n = array.size
    m = float(np.mean(array))
    half = (
        float(special.stdtrit(n - 1, spec.CONFIDENCE))
        * float(np.std(array, ddof=1))
        / math.sqrt(n)
    )
    return (m, m - half, m + half)


def _figures(estimate: spec.Estimate) -> tuple[float, float, float]:
    return (estimate.estimate, estimate.lower, estimate.upper)


def _geometric(
    logs: Sequence[float],
) -> tuple[tuple[float, float, float], tuple[float, float, float]]:
    """The geometric mean's and sigma's figures of samples whose logarithms
    are `logs`, as numpy and scipy compute them of the logarithms: their
    mean less and plus Student's t times their deviation over the square
    root of n, and their deviation by the chi-square's quantiles."""
    array = np.asarray(logs, dtype=np.float64)
    n = array.size
    m = float(np.mean(array))
    s = float(np.std(array, ddof=1))
    half = float(special.stdtrit(n - 1, spec.CONFIDENCE)) * s / math.sqrt(n)
    tail = 1 - spec.CONFIDENCE
    high = float(special.chdtri(n - 1, tail))
    low = float(special.chdtri(n - 1, 1 - tail))
    return (
        (m, m - half, m + half),
        (s, s * math.sqrt((n - 1) / high), s * math.sqrt((n - 1) / low)),
    )


def _raw(held: _expectations.Estimate) -> tuple[float, float, float]:
    return (held.estimate, held.lower, held.upper)


class StatisticsScipyTest(unittest.TestCase):
    def assertSameBits(
        self, found: tuple[float, ...], expected: tuple[float, ...], what: str
    ) -> None:
        self.assertEqual([_bits(x) for x in found], [_bits(x) for x in expected], what)

    def test_the_quantiles_are_scipys_at_every_degree(self) -> None:
        tail = 1 - spec.CONFIDENCE
        for degrees in range(1, _expectations.MOST_SAMPLES):
            found = _expectations.quantiles(degrees)
            assert found is not None
            self.assertSameBits(
                found,
                (
                    float(special.chdtri(degrees, tail)),
                    float(special.chdtri(degrees, 1 - tail)),
                    float(special.stdtrit(degrees, spec.CONFIDENCE)),
                ),
                f"{degrees} degrees",
            )
        self.assertIsNone(_expectations.quantiles(0))
        self.assertIsNone(_expectations.quantiles(_expectations.MOST_SAMPLES))

    def test_sigma_and_mean_are_numpys_and_scipys(self) -> None:
        rng = random.Random(5)
        for n in _SAMPLES:
            for trial in range(2 if n > 1000 else 6):
                scale = 10 ** rng.uniform(-18, 6)
                centre = rng.choice((0.0, 1.0, -3.0, 1e3)) * scale
                values = [centre + rng.gauss(0, 1) * scale for _ in range(n)]
                samples = [Quantity(value=x, unit="V") for x in values]
                what = f"{n} samples, trial {trial}"
                spread = spec.sigma(samples)
                self.assertSameBits(_figures(spread), _sigma(values), what)
                self.assertEqual((spread.samples, spread.unit), (n, "V"))
                self.assertSameBits(_figures(spec.mean(samples)), _mean(values), what)

    def test_samples_are_converted_before_their_statistic(self) -> None:
        """Samples in several units are of their normative unit, each
        converted as quantity.py converts it; and samples in dB, which
        compose by ratio, are refused, as `mean` and `sigma` are the
        arithmetic mean and the standard deviation."""
        rng = random.Random(7)
        for n in (2, 5, 50, 100):
            values = [rng.uniform(1e-6, 1e-2) for _ in range(n)]
            units = [rng.choice(("V", "mV", "uV")) for _ in range(n)]
            samples = [Quantity(value=x, unit=u) for x, u in zip(values, units)]
            volts = [quantities.convert(x, u, "V") for x, u in zip(values, units)]
            self.assertSameBits(_figures(spec.sigma(samples)), _sigma(volts), f"{n}")
            self.assertSameBits(_figures(spec.mean(samples)), _mean(volts), f"{n}")
            levels = [
                Quantity(value=20 * math.log10(x * 1e4), unit="dB") for x in values
            ]
            for statistic in (spec.mean, spec.sigma):
                with self.assertRaisesRegex(
                    ValueError, r"samples in dB are ratios written as their logarithms"
                ):
                    statistic(levels)

    def test_geometric_statistics_are_of_the_logarithms(self) -> None:
        """Of linear samples, the exponentials of numpy's and scipy's figures
        of their natural logarithms, to a few roundings, as numpy's
        logarithm may round otherwise than the platform's; of samples in dB
        and levels, those of their values, to the bit, as `mean`'s and
        `sigma`'s are."""
        rng = random.Random(11)
        for n in (2, 3, 5, 10, 30, 50, 100, 1000):
            for trial in range(4):
                scale = 10 ** rng.uniform(-12, 3)
                width = rng.choice((1e-4, 0.01, 0.3))
                values = [scale * math.exp(rng.gauss(0, width)) for _ in range(n)]
                what = f"{n} samples, trial {trial}"
                samples = [
                    Quantity(value=x, unit="A").SerializeToString() for x in values
                ]
                mean = _expectations.geometric_mean(samples, quantities.QuantityError)
                spread = _expectations.geometric_sigma(
                    samples, quantities.QuantityError
                )
                expected_mean, expected_spread = _geometric(np.log(values).tolist())
                for found, expected in (
                    (_raw(mean), expected_mean),
                    (_raw(spread), expected_spread),
                ):
                    for figure, logarithm in zip(found, expected):
                        self.assertAlmostEqual(
                            math.log(figure), logarithm, delta=1e-12, msg=what
                        )
                self.assertEqual((mean.unit, spread.unit), ("A", "1"))
                self.assertTrue(mean.geometric and spread.geometric and spread.spread)
                self.assertTrue(spread.lower >= 1.0)
                levels = [rng.gauss(-20.0, 3.0) for _ in range(n)]
                expected_mean, expected_spread = _geometric(levels)
                for unit in ("dB", "dBm"):
                    figures = [
                        Quantity(value=x, unit=unit).SerializeToString() for x in levels
                    ]
                    mean = _expectations.geometric_mean(
                        figures, quantities.QuantityError
                    )
                    spread = _expectations.geometric_sigma(
                        figures, quantities.QuantityError
                    )
                    self.assertSameBits(_raw(mean), expected_mean, what)
                    self.assertSameBits(_raw(spread), expected_spread, what)
                    self.assertEqual((mean.unit, spread.unit), (unit, "dB"))


if __name__ == "__main__":
    unittest.main()
