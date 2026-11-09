"""Tests figures.py: the figures of a current over a period, the limits
that each PDK holds them to, the weights of a period's times, and what a
net carries over a period."""

from __future__ import annotations

import unittest
from unittest import mock

import numpy as np

from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.signoff.electromigration import figures as figures_lib
from ic.ledare.signoff.electromigration.figures import (
    FIGURES,
    _trapezoid,
    figure_limits,
    over_period,
    over_periods,
    period_carried,
)
from ic.ledare.signoff.electromigration.testing import TECH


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
        with mock.patch.object(figures_lib, "_BLOCK", 30):
            found = over_periods(response, periods)
        self.assertEqual(len(found), 3)
        for (w, times), figures in zip(periods, found):
            np.testing.assert_allclose(
                figures, _integrated(response @ w, times), rtol=1e-12, atol=1e-15
            )
            # over_period is over_periods of one period, in one block of
            # rows here: what one block gives, small blocks give.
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

    def test_each_times_weight_in_a_periods_integral(self) -> None:
        """By the trapezoid rule, half of each step on either side of a
        time, which add up to the period."""
        self.assertEqual(
            _trapezoid(np.array([0.0, 1.0, 3.0])).tolist(), [0.5, 1.5, 1.0]
        )
        self.assertEqual(_trapezoid(np.array([2.0, 2.5])).tolist(), [0.25, 0.25])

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
