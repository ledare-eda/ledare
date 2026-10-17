"""Tests for `per_gradient`, on measurements made up of a gradient's parts:
what it gets from a linear one, and what it leaves out."""

from __future__ import annotations

import math
import threading
import unittest

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.sim.gradient import Gradient
from ic.ledare.spec.conditions import Condition, nominal
from ic.ledare.spec.spec import per_gradient


def _condition() -> Condition:
    (condition,) = nominal.resolve(pdk_lib.load("gf180mcuD"))
    return condition


# A measurement's change per unit of each gradient along x and y: per V/m
# of threshold (metres), per %/mm of current factor (volts).
_LINEAR = {
    ("threshold", "nmos"): (-20e-6, 3e-6),
    ("threshold", "pmos"): (4e-6, 0.0),
    ("current_factor", "nmos"): (-12e-6, 0.0),
    ("current_factor", "pmos"): (15e-6, -8e-6),
}
# 1 %/mm, as a fraction per metre.
_PERCENT_PER_MM = 10.0


def _linear(gradient: Gradient) -> float:
    x, y = _LINEAR[(gradient.parameter, gradient.polarity)]
    per = (
        gradient.size
        if gradient.parameter == "threshold"
        else (gradient.size / _PERCENT_PER_MM)
    )
    return per * (x * gradient.dx + y * gradient.dy)


class PerGradientTest(unittest.TestCase):
    def test_a_linear_measurement(self) -> None:
        seen: list[Gradient] = []
        lock = threading.Lock()

        def measure(c: Condition) -> float:
            assert c.gradient is not None
            with lock:
                seen.append(c.gradient)
            return 1e-3 + _linear(c.gradient)

        result = per_gradient(measure, _condition())
        # Each parameter and polarity along x and y, both ways: sixteen.
        self.assertEqual(len(set(seen)), 16)
        self.assertEqual({(g.dx, g.dy) for g in seen}, {(1.0, 0.0), (0.0, 1.0)})
        self.assertEqual({abs(g.size) for g in seen}, {10.0})
        t, c = result.threshold, result.current_factor
        self.assertAlmostEqual(t.nmos_x, -20e-6, delta=1e-15)
        self.assertAlmostEqual(t.nmos_y, 3e-6, delta=1e-15)
        self.assertAlmostEqual(t.pmos_x, 4e-6, delta=1e-15)
        self.assertAlmostEqual(c.pmos_y, -8e-6, delta=1e-15)
        self.assertAlmostEqual(t.nmos, math.hypot(20e-6, 3e-6), delta=1e-15)
        self.assertAlmostEqual(c.worst, 12e-6 + math.hypot(15e-6, 8e-6), delta=1e-15)

    def test_a_common_shift_and_the_second_order_are_left_out(self) -> None:
        def measure(c: Condition) -> float:
            assert c.gradient is not None
            g = c.gradient.size
            # A shift that every condition has, and parts even in the
            # gradient: its square, and a curvature along y alone.
            return (
                2e-3 + _linear(c.gradient) + 1e-9 * g * g + 3e-9 * g * g * c.gradient.dy
            )

        result = per_gradient(measure, _condition())
        self.assertAlmostEqual(result.threshold.nmos_x, -20e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.nmos_y, 3e-6, delta=1e-15)
        self.assertAlmostEqual(result.current_factor.pmos_x, 15e-6, delta=1e-15)

    def test_the_worst_adds_the_polarities_worsts(self) -> None:
        """Parts of opposite sign, which one gradient for both polarities
        would cancel, as an OTA's pair and load can, add."""

        def measure(c: Condition) -> float:
            assert c.gradient is not None
            sign = 1.0 if c.gradient.polarity == "nmos" else -1.0
            return sign * 30e-6 * c.gradient.size * c.gradient.dx

        result = per_gradient(measure, _condition())
        self.assertAlmostEqual(result.threshold.nmos_x, 30e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.pmos_x, -30e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.worst, 60e-6, delta=1e-15)

    def test_the_conditions_are_the_given_one_with_a_gradient(self) -> None:
        condition = _condition()
        conditions: list[Condition] = []

        def measure(c: Condition) -> float:
            conditions.append(c)
            return 0.0

        per_gradient(measure, condition)
        for c in conditions:
            self.assertEqual(c.corner, condition.corner)
            self.assertEqual(c.temperature_c, condition.temperature_c)
            self.assertIn("gradient", c.describe())


if __name__ == "__main__":
    unittest.main()
