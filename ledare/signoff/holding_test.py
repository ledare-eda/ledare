"""Tests of how a check holds a simulated value to a figure (holding.py):
a value's tolerance by its unit and the analysis's reltol, and a value held
to a limit; and the crate's results, of every type that the checks give
it, against holding.py's operators as they were, to the type and the bit,
with their errors in their order."""

from __future__ import annotations

import math
import random
import unittest
from typing import Any

import numpy as np

from ledare.signoff import holding
from ledare.signoff.holding import MA_PER_UM, VOLTS, tolerance
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL


class ToleranceTest(unittest.TestCase):
    def test_each_value_adds_its_own(self) -> None:
        """A node's voltage, its reltol of itself and vntol; a difference of
        two nodes', both's; a current per um, its reltol of itself alone."""
        self.assertEqual(tolerance(STATIC_RELTOL, VOLTS, 1.8), 1e-6 * 1.8 + VNTOL)
        # Of a gate at 3.63 V over a source at 0 V: 1e-6 of 3.63 V and two
        # vntols.
        self.assertAlmostEqual(tolerance(STATIC_RELTOL, VOLTS, 3.63, 0.0), 5.63e-6)
        self.assertAlmostEqual(tolerance(TRANSIENT_RELTOL, VOLTS, 1.95, 0.0), 1.952e-3)
        self.assertEqual(tolerance(STATIC_RELTOL, MA_PER_UM, -0.5), 5e-7)

    def test_at_each_time(self) -> None:
        within = tolerance(
            TRANSIENT_RELTOL, VOLTS, np.array([0.0, -1.0]), np.array([2.0, 1.0])
        )
        np.testing.assert_allclose(within, [2e-3 + 2 * VNTOL, 2e-3 + 2 * VNTOL])


class HeldTest(unittest.TestCase):
    def test_over_where_beyond_its_tolerance(self) -> None:
        held = holding.held(0.5005, 0.5, 0.5005 - 1e-3)
        self.assertEqual((held.limit, held.over), (0.5, False))
        self.assertAlmostEqual(held.ratio, 1.001)
        self.assertTrue(holding.held(0.51, 0.5, 0.509).over)

    def test_a_limit_of_nothing(self) -> None:
        self.assertEqual(holding.held(0.2, 0.0, 0.1).ratio, math.inf)
        self.assertEqual(holding.held(0.0, 0.0, -1e-6).ratio, 0.0)


def _old_tolerance(reltol: Any, unit: Any, *values: Any) -> Any:
    """holding.py's `tolerance` before the crate."""
    total: Any = 0.0
    for value in values:
        total = total + abs(value)
    return reltol * total + len(values) * unit.absolute


def _old_held(value: Any, limit: Any, beyond: Any) -> tuple[Any, Any, Any]:
    """holding.py's `held` before the crate, as a tuple."""
    over = beyond > limit
    if limit > 0:
        return limit, value / limit, over
    return limit, math.inf if over else 0.0, over


def _bits(value: Any) -> tuple[Any, ...]:
    """A result's type, and its dtype, shape and bytes, or its float's."""
    if isinstance(value, np.ndarray | np.generic):
        return type(value), value.dtype, np.shape(value), np.asarray(value).tobytes()
    return type(value), np.float64(value).tobytes()


# The module's functions as the tests below call them, with values of
# every kind, beside its overloads' types.
_tolerance: Any = tolerance
_held: Any = holding.held


class OldOperatorsTest(unittest.TestCase):
    """The crate computes with the values' own operators, so its results
    are holding.py's of every kind that the checks give: Python's floats,
    numpy's float64 scalars and arrays of the times of a period, bools of
    a comparison, NaNs, infinities and signed zeros among them."""

    def _value(self, rng: random.Random) -> Any:
        special = [0.0, -0.0, math.inf, -math.inf, math.nan, 5e-324, 1.8]
        x = rng.choice(special) if rng.random() < 0.2 else rng.uniform(-5, 5)
        kind = rng.randrange(5)
        if kind == 0:
            return x
        if kind == 1:
            return np.float64(x)
        if kind == 2:
            return rng.randrange(-3, 4)
        if kind == 3:
            return np.float32(x)
        return np.array([rng.choice(special + [x]) for _ in range(rng.randrange(4))])

    def test_the_tolerance_as_holding_py_gave_it(self) -> None:
        rng = random.Random(14)
        for _ in range(3000):
            reltol = rng.choice([STATIC_RELTOL, TRANSIENT_RELTOL, np.float64(1e-3), 0])
            unit = rng.choice([VOLTS, MA_PER_UM, holding.Unit(float(np.float64(1e-6)))])
            values = [self._value(rng) for _ in range(rng.randrange(4))]
            try:
                expected = _bits(_old_tolerance(reltol, unit, *values))
            except ValueError as error:
                # Arrays of shapes that don't broadcast.
                with self.assertRaises(ValueError) as raised:
                    _tolerance(reltol, unit, *values)
                self.assertEqual(str(raised.exception), str(error))
                continue
            self.assertEqual(_bits(_tolerance(reltol, unit, *values)), expected)

    def test_held_as_holding_py_gave_it(self) -> None:
        rng = random.Random(15)
        for _ in range(3000):
            value, beyond = self._value(rng), self._value(rng)
            limit = rng.choice([0.0, 0, 0.5, np.float64(0.5), -1.0, math.nan])
            try:
                old = _old_held(value, limit, beyond)
            except (ValueError, ZeroDivisionError) as error:
                with self.assertRaises(type(error)) as raised:
                    _held(value, limit, beyond)
                self.assertEqual(str(raised.exception), str(error))
                continue
            new = _held(value, limit, beyond)
            self.assertIs(new.limit, limit)
            self.assertEqual(_bits(new.ratio), _bits(old[1]))
            self.assertEqual(_bits(new.over), _bits(old[2]))

    def test_a_values_error_comes_before_the_units(self) -> None:
        """A value without a magnitude raises before the unit, which hasn't
        an `absolute`, is read, as holding.py's `abs` raised first."""
        for args in (("1.8",), (1.8, "x"), ()):
            with self.subTest(args=args):
                with self.assertRaises((TypeError, AttributeError)) as old:
                    _old_tolerance(STATIC_RELTOL, object(), *args)
                with self.assertRaises((TypeError, AttributeError)) as new:
                    _tolerance(STATIC_RELTOL, object(), *args)
                self.assertIs(type(new.exception), type(old.exception))
                self.assertEqual(str(new.exception), str(old.exception))


if __name__ == "__main__":
    unittest.main()
