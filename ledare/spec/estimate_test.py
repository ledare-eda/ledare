# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that spec.py's `Estimate`, whose arithmetic is the expectation
core's (ledare/spec/estimates.rs), is the frozen dataclass that it was:
made by position or keyword, with its defaults, frozen, equal and hashed by
its fields, a NaN among them too, written by `repr`, copied and pickled,
and taken apart by `dataclasses`' helpers and by a pattern; and that an
operation keeps each field that it leaves as it was as the operand's own
object, as `dataclasses.replace` did."""

import copy
import dataclasses
import math
import pickle
import unittest

from ledare.quantity.quantity import Quantity
from ledare.spec.spec import CONFIDENCE, Estimate, mean

_NAMES = (
    "estimate",
    "lower",
    "upper",
    "samples",
    "confidence",
    "spread",
    "unit",
    "difference",
)


@dataclasses.dataclass(frozen=True)
class _Dataclass:
    """The dataclass that `Estimate` was, its fields and their defaults."""

    estimate: float
    lower: float
    upper: float
    samples: int
    confidence: float = CONFIDENCE
    spread: bool = False
    unit: str = ""
    difference: bool = False


class EstimateTest(unittest.TestCase):
    def test_it_is_made_by_position_or_keyword_with_its_defaults(self) -> None:
        by_position = Estimate(1.0, 0.8, 1.3, 10, unit="V")
        by_keyword = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10, unit="V")
        self.assertEqual(by_position, by_keyword)
        self.assertEqual(
            (by_position.confidence, by_position.spread), (CONFIDENCE, False)
        )
        self.assertFalse(by_position.difference)

    def test_it_is_frozen(self) -> None:
        estimate = Estimate(1.0, 0.8, 1.3, 10)
        with self.assertRaisesRegex(
            dataclasses.FrozenInstanceError, "^cannot assign to field 'estimate'$"
        ):
            estimate.estimate = 2.0  # ty: ignore[invalid-assignment]
        with self.assertRaises(dataclasses.FrozenInstanceError):
            del estimate.unit  # ty: ignore[invalid-assignment]

    def test_it_is_equal_hashed_and_written_as_the_dataclass(self) -> None:
        fields = (1.0, 0.8, 1.3, 10, 0.95, True, "V", True)
        estimate, dataclass = Estimate(*fields), _Dataclass(*fields)
        self.assertEqual(estimate, Estimate(*fields))
        self.assertNotEqual(estimate, Estimate(*fields[:-1], False))
        self.assertNotEqual(estimate, dataclass)
        self.assertEqual(hash(estimate), hash(dataclass))
        self.assertEqual(
            repr(estimate), repr(dataclass).replace("_Dataclass", "Estimate")
        )

    def test_dataclasses_helpers_and_patterns_take_it_apart(self) -> None:
        estimate = Estimate(1.0, 0.0, 2.0, 2, unit="V")
        self.assertTrue(dataclasses.is_dataclass(estimate))
        self.assertEqual(
            tuple(field.name for field in dataclasses.fields(estimate)), _NAMES
        )
        self.assertEqual(Estimate.__match_args__, _NAMES)
        widened = dataclasses.replace(estimate, upper=3.0)
        self.assertEqual((widened.upper, widened.unit), (3.0, "V"))
        self.assertEqual(
            dataclasses.asdict(estimate),
            dict(zip(_NAMES, (1.0, 0.0, 2.0, 2, CONFIDENCE, False, "V", False))),
        )
        match estimate:
            case Estimate(value, lower, upper, samples, unit="V"):
                self.assertEqual((value, lower, upper, samples), (1.0, 0.0, 2.0, 2))
            case _:
                self.fail("the pattern doesn't take it apart")

    def test_an_estimate_of_a_nan_is_equal_to_itself_and_keeps_its_hash(self) -> None:
        made = Estimate(math.nan, 0.0, 2.0, 2)
        # Of samples one of which is infinite, as a mean of them is: an
        # infinite estimate between bounds that aren't numbers.
        infinite = mean(
            [Quantity(value=math.inf, unit="V"), Quantity(value=1.0, unit="V")]
        )
        self.assertEqual(infinite.estimate, math.inf)
        self.assertTrue(math.isnan(infinite.lower) and math.isnan(infinite.upper))
        for estimate in (made, infinite):
            with self.subTest(estimate=estimate):
                self.assertEqual(estimate, estimate)
                self.assertEqual(hash(estimate), hash(estimate))
                self.assertEqual({estimate: "found"}[estimate], "found")
                self.assertEqual(copy.copy(estimate), estimate)
                self.assertEqual(copy.deepcopy(estimate), estimate)

    def test_an_operation_keeps_the_fields_that_it_leaves(self) -> None:
        """As `dataclasses.replace` kept each field that it didn't replace:
        so an estimate that `abs` or `to` leaves as it was is equal to it, of
        its own objects, and one that an operation changes keeps those that
        it leaves. An operation of a NaN raises, as no limit holds a
        statistic that isn't finite."""
        volts = Estimate(1.5, 0.5, 2.0, 2, unit="V")
        self.assertEqual(abs(volts), volts)
        self.assertIs(abs(volts).estimate, volts.estimate)
        self.assertIs(volts.to("V").estimate, volts.estimate)
        converted = volts.to("mV")
        self.assertIs(converted.samples, volts.samples)
        self.assertEqual((converted.unit, converted.lower), ("mV", 500.0))
        scaled = 3 * volts
        self.assertIs(scaled.confidence, volts.confidence)
        self.assertEqual((scaled.lower, scaled.upper), (0.5 * 3, 2.0 * 3))
        self.assertIsInstance(scaled, Estimate)
        nan = Estimate(math.nan, 0.5, 2.0, 2, unit="V")
        for name, operation in (
            ("abs", lambda: abs(nan)),
            ("to", lambda: nan.to("V")),
            ("scale", lambda: 3 * nan),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(ValueError, "which isn't finite"),
            ):
                operation()

    def test_it_is_copied_and_pickled(self) -> None:
        estimate = Estimate(1.0, 0.8, 1.3, 10, spread=True, unit="mV")
        for copied in (
            copy.copy(estimate),
            copy.deepcopy(estimate),
            pickle.loads(pickle.dumps(estimate)),
        ):
            self.assertEqual(copied, estimate)
            self.assertIsInstance(copied, Estimate)
            self.assertEqual((3 * copied).upper, (3 * estimate).upper)


if __name__ == "__main__":
    unittest.main()
