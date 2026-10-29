"""Tests figures.py: the figures of a current over a period, the limits
that each PDK holds them to, the weights of a period's times, and what a
net carries over a period."""

from __future__ import annotations

import unittest

import numpy as np

from ic.ledare.layout.electromigration.figures import (
    FIGURES,
    _trapezoid,
    figure_limits,
    over_period,
    period_carried,
)
from ic.ledare.layout.electromigration.testing import TECH
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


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


if __name__ == "__main__":
    unittest.main()
