"""Tests figures.py: the figures of a current over a period, the limits
that each PDK holds them to, and what a net carries over a period, through
the crate that finds them; how it finds them, its weights, its exact
comparison of peaks and which periods and regions it integrates once, are
figures_tests.rs'."""

from __future__ import annotations

import unittest

import numpy as np

from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.figures import (
    FIGURES,
    figure_limits,
    over_period,
    over_periods,
    period_carried,
)
from ledare.signoff.electromigration.testing import TECH


class FiguresTest(unittest.TestCase):
    """The figures of a current over a period, and their limits."""

    def test_the_figures_of_a_current_over_a_period(self) -> None:
        """Its time average's size; its average over the direction with
        the higher peak; its larger direction's average; and its RMS: each
        exact for a current linear between times, also where it changes
        sign within a step."""
        one = np.array([[1.0]])
        figures = over_period(
            one, np.array([[0.0, 2.0, 0.0, -1.0, 0.0]]), np.arange(5.0)
        )
        np.testing.assert_allclose(figures[0], [0.25, 0.5, 0.5, np.sqrt(5 / 6)])
        figures = over_period(one, np.array([[1.0, -1.0]]), np.array([0.0, 1.0]))
        np.testing.assert_allclose(
            figures[0], [0, 0.25, 0.25, np.sqrt(1 / 3)], atol=1e-15
        )
        # A tall short pulse one way and a long low current the other: the
        # higher peak, not the larger average, chooses the direction.
        figures = over_period(
            one,
            np.array([[0.0, 4.0, 0.0, -1.0, -1.0, -1.0, 0.0]]),
            np.array([0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0]),
        )
        np.testing.assert_allclose(figures[0][:3], [0.2, 0.4, 0.6])
        # Two regions' currents, a wire carrying their difference.
        figures = over_period(
            np.array([[1.0, -1.0], [2.0, 0.0]]),
            np.array([[1.0, 1.0], [1.0, 1.0]]),
            np.array([0.0, 1.0]),
        )
        np.testing.assert_allclose(figures, [[0, 0, 0, 0], [2, 2, 2, 2]])

    def test_the_figures_over_several_periods(self) -> None:
        """Over several periods together, a block of rows at a time, each
        period's figures are those that integrating each row's current step
        by step gives, from its values at either end of each step: of 40
        rows of the currents of 3 regions, over periods of their own times,
        one with a step of no length, currents that change sign within
        steps."""
        rng = np.random.default_rng(7)
        response = rng.normal(size=(40, 3))
        periods = []
        for length in (9, 14, 2):
            times = np.cumsum(rng.uniform(0.5, 1.5, size=length))
            if length > 2:
                times[4] = times[3]
            periods.append((rng.normal(size=(3, length)), times))
        found = over_periods(response, periods)
        self.assertEqual(len(found), 3)
        for (w, times), figures in zip(periods, found):
            np.testing.assert_allclose(
                figures, _integrated(response @ w, times), rtol=1e-12, atol=1e-15
            )
            # over_period is over_periods of one period.
            np.testing.assert_allclose(
                over_period(response, w, times), figures, rtol=1e-12, atol=1e-15
            )

    def test_the_limits_that_each_pdk_holds_a_current_to(self) -> None:
        """GF180MCU holds a reversing current's average over the direction
        with the higher peak to its bidirectional limit, and gives no RMS
        limit; SKY130, which gives no bidirectional limit, each direction's
        average to its steady limit, and its metals' RMS to their RMS
        limit. A layer that no source limits is reported by its values."""
        sky130 = Tech(pdk_lib.load("sky130A"))
        nan = float("nan")
        cases = [
            (TECH, 125, "m1", "", (0.67, 1.0, nan, nan)),
            (TECH, 125, "contact", "poly", (0.14, 0.21, nan, nan)),
            (TECH, 125, "capm", "", (0.0, nan, 0.0, nan)),
            (sky130, 90, "m1", "", (2.8, nan, 2.8, 6.1)),
            (sky130, 90, "via1", "", (0.29, nan, 0.29, nan)),
            (sky130, 90, "li", "", (0.0, nan, 0.0, nan)),
        ]
        for tech, celsius, layer, below, expected in cases:
            with self.subTest(pdk=tech.name, layer=layer):
                np.testing.assert_equal(
                    figure_limits(tech, celsius, layer, below), expected
                )

    def test_duplicate_regions_and_periods_are_integrated_once(self) -> None:
        """Repeated current histories share response columns, and repeated
        periods reuse their integrals, while results keep the given order.
        Distinct allocations, array strides and storage order don't change
        the sampled currents."""
        rng = np.random.default_rng(17)
        response = rng.normal(size=(7, 5))
        regions = [0, 1, 0, 2, 0]
        a = rng.normal(size=(3, 9))[regions]
        b = rng.normal(size=(3, 6))[regions]
        ta, tb = np.arange(9.0), np.arange(6.0)
        # A noncontiguous view holding the same samples as b.
        strided = np.zeros((5, 12))
        strided[:, ::2] = b
        periods = [
            (a, ta),
            (b, tb),
            (np.asfortranarray(a), ta.copy()),
            (strided[:, ::2], tb.copy()),
        ]
        original = [(w.copy(), times.copy()) for w, times in periods]
        # That the quadratic form sees three current histories at two
        # periods is figures_tests.rs'.
        found = over_periods(response, periods)
        self.assertEqual(len(found), len(periods))
        for (w, times), figures in zip(periods, found):
            np.testing.assert_allclose(
                figures, _integrated(response @ w, times), rtol=1e-12, atol=1e-15
            )
        for (w, times), (before_w, before_times) in zip(periods, original):
            np.testing.assert_array_equal(w, before_w)
            np.testing.assert_array_equal(times, before_times)
        # An array per original period, as before deduplication.
        saved = found[2].copy()
        found[0][:] = -1
        np.testing.assert_array_equal(found[2], saved)

    def test_regions_must_match_exactly_at_every_period(self) -> None:
        """Regions that match in one period but differ by even one float
        in another must not share their response coefficients."""
        a = np.array([[0.0, 2.0, -1.0]] * 3)
        b = a.copy()
        b[1, 1] = np.nextafter(b[1, 1], np.inf)
        response = np.array([[1.0, 2.0, 3.0], [-1.0, 1.0, 0.0]])
        periods = [(a, np.arange(3.0)), (b, np.arange(3.0))]
        found = over_periods(response, periods)
        for (w, times), figures in zip(periods, found):
            np.testing.assert_allclose(
                figures, _integrated(response @ w, times), rtol=1e-12, atol=1e-15
            )

    def test_grouping_preserves_the_direction_of_nearly_equal_peaks(self) -> None:
        """Regrouping coefficients can turn unequal peaks into a tie, but
        the two directions' averages can differ enough to hide a failure.
        Keep the original peak comparison, for either sign and either
        direction having the larger peak. The peaks are within rounding of
        each other, so the reference, which compares the product's rounded
        peaks, can choose either direction on a machine's BLAS: it is held
        to the figures that don't depend on the direction, and the
        bidirectional figure to exact arithmetic's direction."""
        x = np.array([0.0, 0.1, 0.0, 0.0, 0.0, 0.0]) / 128
        y = np.array([0.0, 0.0, 0.0, -1.0, -1.0, 0.0]) / 128
        w = np.stack([x, y, x])
        times = np.array([0.0, 1.0, 2.0, 2.5, 4.0, 4.5]) * 1e-9
        limits = figure_limits(TECH, 125, "m1", "")
        for middle, bidirectional in (
            (0.08, 1.1377777777777778),
            (0.08 - 4 * np.spacing(0.08), 0.5688888888888889),
        ):
            for sign in (1, -1):
                with self.subTest(middle=middle, sign=sign):
                    response = np.array([[0.1, middle, 0.7]]) * (4096 * sign)
                    found = over_periods(response, [(w, times), (w.copy(), times)])
                    undirected = [0, 2, 3]
                    for figures in found:
                        np.testing.assert_allclose(
                            figures[:, undirected],
                            _integrated(response @ w, times)[:, undirected],
                            rtol=1e-12,
                        )
                        self.assertAlmostEqual(figures[0, 1], bidirectional)
                        ratio = max(
                            figures[0, 0] / limits[0], figures[0, 1] / limits[1]
                        )
                        self.assertEqual(ratio > 1, middle == 0.08)

    def test_periods_must_match_both_currents_and_time_samples(self) -> None:
        a = np.array([[0.0, 2.0, 1.0]])
        b = a.copy()
        b[0, 1] = np.nextafter(b[0, 1], np.inf)
        ta, tb = np.array([0.0, 0.25, 1.0]), np.array([0.0, 0.75, 1.0])
        periods = [(a, ta), (a, tb), (b, ta), (a.copy(), ta.copy())]
        response = np.ones((1, 1))
        found = over_periods(response, periods)
        for (w, times), figures in zip(periods, found):
            np.testing.assert_allclose(
                figures, _integrated(response @ w, times), rtol=1e-12, atol=1e-15
            )
        self.assertNotEqual(found[0][0, 0], found[1][0, 0])

    def test_what_a_net_carries_over_a_period(self) -> None:
        """At each time the larger of what its regions let in and what they
        draw: averaged over the period, and its most; none without
        regions."""
        times = np.array([0.0, 1.0, 2.0])
        balanced = np.array([[1.0, 1.0, 1.0], [-1.0, -1.0, -1.0]])
        self.assertEqual(period_carried(times, balanced), (1.0, 1.0))
        # 2 in, then nothing, then 1 out: weighted 0.5, 1 and 0.5.
        uneven = np.array([[2.0, 0.0, 0.0], [0.0, 0.0, -1.0]])
        self.assertEqual(period_carried(times, uneven), (0.75, 2.0))
        self.assertEqual(period_carried(times, np.zeros((0, 3))), (0.0, 0.0))

    def test_no_cross_sections_or_cuts(self) -> None:
        figures = over_period(np.zeros((0, 2)), np.ones((2, 3)), np.arange(3.0))
        self.assertEqual(figures.shape, (0, len(FIGURES)))

    def test_no_rows_and_times_of_another_rank(self) -> None:
        """No cross-section or cut gives each period no figure, whatever
        its currents and times, as base did; times of another rank than a
        vector are refused, as base refused them."""
        found = over_periods(np.zeros((0, 1)), [(np.zeros((1, 0)), np.zeros(0))])
        self.assertEqual([f.shape for f in found], [(0, len(FIGURES))])
        with self.assertRaises(ValueError):
            over_period(
                np.ones((1, 1)),
                np.ones((1, 6)),
                np.array([[0.0, 0.5, 1.0], [1.0, 1.5, 2.0]]),
            )
        with self.assertRaises(ValueError):
            over_period(np.ones((1, 1)), np.ones((1, 1)), np.array(0.0))
        with self.assertRaises(ValueError):
            period_carried(np.array(0.0), np.ones((1, 1)))

    def test_no_periods(self) -> None:
        self.assertEqual(over_periods(np.ones((2, 3)), []), [])

    def test_no_regions_carrying_current(self) -> None:
        periods = [
            (np.zeros((0, 3)), np.arange(3.0)),
            (np.zeros((0, 4)), np.arange(4.0)),
            (np.zeros((0, 3)), np.arange(3.0)),
        ]
        found = over_periods(np.zeros((2, 0)), periods)
        self.assertEqual(len(found), len(periods))
        for figures in found:
            np.testing.assert_array_equal(figures, np.zeros((2, len(FIGURES))))


def _integrated(current: np.ndarray, times: np.ndarray) -> np.ndarray:
    """The `FIGURES` of each row of `current`, linear between `times`, over
    their period, integrated step by step: a reference for `over_periods`."""
    period = times[-1] - times[0]
    found = []
    for row in current:
        mean = size = square = 0.0
        for a, b, step in zip(row[:-1], row[1:], np.diff(times)):
            mean += (a + b) / 2 * step
            square += (a * a + a * b + b * b) / 3 * step
            if a * b < 0:
                size += (a * a + b * b) / (2 * (abs(a) + abs(b))) * step
            else:
                size += (abs(a) + abs(b)) / 2 * step
        mean, size, square = mean / period, size / period, square / period
        up, down = max((size + mean) / 2, 0.0), max((size - mean) / 2, 0.0)
        higher = row.max() >= -row.min()
        found.append(
            [abs(mean), up if higher else down, max(up, down), np.sqrt(max(square, 0))]
        )
    return np.array(found)


if __name__ == "__main__":
    unittest.main()
