"""Tests for gradient reduction, on measurements made up of a gradient's parts:
what it gets from a linear one, and what it leaves out."""

from __future__ import annotations

import math
import threading
import unittest

from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.sim.gradient import Gradient
from ledare.spec.conditions import Condition, nominal
from ledare.spec.spec import (
    gradient_conditions,
    gradient_sensitivities,
    gradient_sensitivity,
)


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


def _volts(value: float) -> Quantity:
    return Quantity(value=value, unit="V")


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

        result = gradient_sensitivity(
            [_volts(measure(c)) for c in gradient_conditions(_condition())]
        )
        # Each parameter and polarity along x and y, both ways: sixteen.
        self.assertEqual(len(set(seen)), 16)
        self.assertEqual({(g.dx, g.dy) for g in seen}, {(1.0, 0.0), (0.0, 1.0)})
        self.assertEqual({abs(g.size) for g in seen}, {10.0})
        t, c = result.threshold, result.current_factor
        self.assertAlmostEqual(t.nmos_x.value, -20e-6, delta=1e-15)
        self.assertAlmostEqual(t.nmos_y.value, 3e-6, delta=1e-15)
        self.assertAlmostEqual(t.pmos_x.value, 4e-6, delta=1e-15)
        self.assertAlmostEqual(c.pmos_y.value, -8e-6, delta=1e-15)
        self.assertAlmostEqual(t.nmos.value, math.hypot(20e-6, 3e-6), delta=1e-15)
        self.assertAlmostEqual(
            c.worst.value, 12e-6 + math.hypot(15e-6, 8e-6), delta=1e-15
        )

    def test_a_common_shift_and_the_second_order_are_left_out(self) -> None:
        def measure(c: Condition) -> float:
            assert c.gradient is not None
            g = c.gradient.size
            # A shift that every condition has, and parts even in the
            # gradient: its square, and a curvature along y alone.
            return (
                2e-3 + _linear(c.gradient) + 1e-9 * g * g + 3e-9 * g * g * c.gradient.dy
            )

        result = gradient_sensitivity(
            [_volts(measure(c)) for c in gradient_conditions(_condition())]
        )
        self.assertAlmostEqual(result.threshold.nmos_x.value, -20e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.nmos_y.value, 3e-6, delta=1e-15)
        self.assertAlmostEqual(result.current_factor.pmos_x.value, 15e-6, delta=1e-15)

    def test_the_worst_adds_the_polarities_worsts(self) -> None:
        """Parts of opposite sign, which one gradient for both polarities
        would cancel, as an OTA's pair and load can, add."""

        def measure(c: Condition) -> float:
            assert c.gradient is not None
            sign = 1.0 if c.gradient.polarity == "nmos" else -1.0
            return sign * 30e-6 * c.gradient.size * c.gradient.dx

        result = gradient_sensitivity(
            [_volts(measure(c)) for c in gradient_conditions(_condition())]
        )
        self.assertAlmostEqual(result.threshold.nmos_x.value, 30e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.pmos_x.value, -30e-6, delta=1e-15)
        self.assertAlmostEqual(result.threshold.worst.value, 60e-6, delta=1e-15)

    def test_several_measurements_from_the_same_simulations(self) -> None:
        calls: list[Condition] = []
        lock = threading.Lock()

        def measure(c: Condition) -> dict[str, float]:
            assert c.gradient is not None
            with lock:
                calls.append(c)
            return {"a": _linear(c.gradient), "b": -2 * _linear(c.gradient)}

        result = gradient_sensitivities(
            [
                {key: _volts(value) for key, value in measure(c).items()}
                for c in gradient_conditions(_condition())
            ]
        )
        self.assertEqual(len(calls), 16)
        self.assertEqual(set(result), {"a", "b"})
        self.assertAlmostEqual(result["a"].threshold.nmos_x.value, -20e-6, delta=1e-15)
        self.assertAlmostEqual(result["b"].threshold.nmos_x.value, 40e-6, delta=1e-15)
        self.assertAlmostEqual(
            result["b"].current_factor.worst.value,
            2 * result["a"].current_factor.worst.value,
            delta=1e-15,
        )

    def test_several_measurements_have_the_same_keys(self) -> None:
        def measure(c: Condition) -> dict[str, float]:
            assert c.gradient is not None
            return {"a": 0.0} if c.gradient.size > 0 else {"b": 0.0}

        with self.assertRaises(ValueError):
            gradient_sensitivities(
                [
                    {key: _volts(value) for key, value in measure(c).items()}
                    for c in gradient_conditions(_condition())
                ]
            )

    def test_the_conditions_are_the_given_one_with_a_gradient(self) -> None:
        condition = _condition()
        conditions: list[Condition] = []

        def measure(c: Condition) -> float:
            conditions.append(c)
            return 0.0

        gradient_sensitivity(
            [_volts(measure(c)) for c in gradient_conditions(condition)]
        )
        for c in conditions:
            self.assertEqual(c.corner, condition.corner)
            self.assertEqual(c.temperature_c, condition.temperature_c)
            self.assertIn("gradient", c.describe())


if __name__ == "__main__":
    unittest.main()
