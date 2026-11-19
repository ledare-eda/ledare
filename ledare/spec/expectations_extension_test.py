"""The expectation core in Rust, ledare.spec._expectations
(expectations_extension.rs), imported as spec.py imports it: an
expectation's values cross as `ledare.Quantity`'s bytes and a statistic as
`ledare.Statistic`'s, a condition as a bool and what spec.py refused as its
words, several values (`every`, `each`) as the crate's own values, its
limit's bounds as quantities, by key of `each`'s, and the measurement that
it records as `ledare.Measurement`'s bytes, and of gradients a
measurement's values at the cases and a sensitivity's figures as floats; its
errors are ValueErrors and
TypeErrors in the words that spec.py raised, or of a quantity the caller's
own class; and it is a library of its own, apart from the layout's core,
the quantities' extension and the reports'. expectations_rust_test tests
what the crate computes, and spec_test the Python API over it."""

import math
import random
import struct
import sys
import unittest
from collections.abc import Sequence

from ledare.quantity import quantity_pb2
from ledare.sim.tolerances import VNTOL
from ledare.spec import _expectations, expectations_pb2, holds_pb2, measurement_pb2


class _QuantityError(ValueError):
    """The caller's error of a quantity, as quantity.py's `QuantityError`,
    which this test doesn't import, so as not to import its extension."""


def _q(value: float, unit: str) -> bytes:
    return quantity_pb2.Quantity(value=value, unit=unit).SerializeToString()


def _quantity(value: float, unit: str) -> tuple[str, bytes]:
    return ("quantity", _q(value, unit))


def _expectation(
    value: tuple[str, object] | _expectations.Every,
    label: str = "x",
    holds: int = holds_pb2.HOLDS_UNSPECIFIED,
) -> _expectations.Expectation:
    return _expectations.expectation(label, value, holds, _QuantityError)


def _every(values: Sequence[tuple[str, object]], start: int = 0) -> _expectations.Every:
    return _expectations.every(None, start, values)


def _each(names: list[str], values: Sequence[object]) -> _expectations.Each:
    return _expectations.each(names, 0, values)


def _recorded_all(made: list[_expectations.Made]) -> list[measurement_pb2.Measurement]:
    return [_recorded(one) for one in made]


def _recorded(made: _expectations.Made) -> measurement_pb2.Measurement:
    return measurement_pb2.Measurement.FromString(made.record())


class ExpectationsExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_expectations.__file__.endswith("ledare/spec/_expectations.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)
        self.assertNotIn("ledare.spec._reports", sys.modules)

    def test_a_measurement_crosses_as_its_message(self) -> None:
        measured = _recorded(_expectation(_quantity(0.5, "mV")).at_most(_q(1, "V")))
        self.assertEqual(measured.label, "x")
        self.assertEqual(measured.unit, "V")
        self.assertEqual(measured.limit, measurement_pb2.Limit(at_most=1.0))
        self.assertTrue(measured.passed and measured.quantity)
        # Its test and condition are the recording's.
        self.assertEqual(measured.test, "")
        self.assertFalse(measured.HasField("condition"))
        # A bound of 0 is a bound, which the oneof keeps.
        at_zero = _recorded(_expectation(_quantity(1, "V")).at_least(_q(0, "V")))
        self.assertEqual(at_zero.limit.WhichOneof("kind"), "at_least")
        # A margin of -0 keeps its sign, as Python's message kept it.
        zero = _recorded(_expectation(_quantity(0.0, "V")).at_most(_q(-0.0, "V")))
        self.assertEqual(math.copysign(1.0, zero.margin), -1.0)

    def test_a_statistic_crosses_as_its_message(self) -> None:
        statistic = expectations_pb2.Statistic(
            estimate=1.0, lower=0.8, upper=1.3, samples=10, confidence=0.95, unit="V"
        )
        expectation = _expectation(("statistic", statistic.SerializeToString()))
        measured = _recorded(expectation.at_most(_q(1.2, "V")))
        self.assertEqual(measured.value, 1.3)
        self.assertEqual(
            measured.sampled,
            measurement_pb2.Sampled(estimate=1.0, samples=10, confidence=0.95),
        )
        self.assertFalse(measured.passed)

    def test_of_several_values_the_one_nearest_failing_is_recorded(self) -> None:
        values = [_quantity(v, "V") for v in [1, 3, 2, 3, 0.5]]
        expectation = _expectation(_every(values), "swing")
        measured = _recorded(expectation.at_most(_q(4, "V")))
        self.assertEqual(measured.every, measurement_pb2.Every(key="1", count=5))
        self.assertEqual((measured.value, measured.margin), (3.0, 1.0))
        conditions = _every([("condition", True), ("condition", False)])
        functional = _recorded(_expectations.functional("ready", conditions))
        self.assertEqual(functional.every.key, "1")
        self.assertFalse(functional.passed)
        self.assertFalse(functional.quantity)
        one = _recorded(_expectations.functional("ready", True))
        self.assertTrue(one.passed and not one.HasField("every"))

    def test_several_values_are_named_by_their_keys_or_positions(self) -> None:
        later = _expectation(_every([_quantity(1, "V"), _quantity(2, "V")], start=1))
        self.assertEqual(_recorded(later.at_most(_q(4, "V"))).every.key, "2")
        keyed = _expectations.every(["outa", "outb"], 0, [_quantity(2, "V")] * 2)
        self.assertEqual(
            _recorded(_expectation(keyed).at_most(_q(4, "V"))).every.key, "outa"
        )
        with self.assertRaisesRegex(ValueError, "^every: no values"):
            _every([])

    def test_a_refusal_of_a_value_is_a_type_error_by_its_key(self) -> None:
        with self.assertRaisesRegex(TypeError, r"^every \[1\]: not a V$"):
            _every([_quantity(1, "V"), ("refused", "not a V")])
        with self.assertRaisesRegex(TypeError, "^every: the values are all conditions"):
            _every([("condition", True), _quantity(1, "V")])
        with self.assertRaisesRegex(
            TypeError, r"^each \[b\]: a functional check holds"
        ):
            _each(["a", "b"], [_quantity(1, "V"), ("condition", True)])
        with self.assertRaisesRegex(
            TypeError, "^x: a condition is checked by expect_true"
        ):
            _expectation(("condition", False))

    def test_each_value_is_a_measurement_of_its_own_with_a_limit_by_key(self) -> None:
        ratios = _each(
            ["outa", "outb"], [_quantity(1, "V"), _every([_quantity(2, "V")])]
        )
        expectations = _expectations.Expectations(
            ratios, "ratio_{}", holds_pb2.HOLDS_UNSPECIFIED, _QuantityError
        )
        limit = (
            "own",
            [("outb", ("quantity", _q(1.5, "V"))), ("outa", ("quantity", _q(2, "V")))],
        )
        measured = _recorded_all(expectations.at_most(limit))
        self.assertEqual(
            [(m.label, m.passed, m.HasField("every")) for m in measured],
            [("ratio_outa", True, False), ("ratio_outb", False, True)],
        )
        with self.assertRaisesRegex(
            ValueError, r"^ratio_\{\}: a limit's keys \['outa'\] aren't the values'"
        ):
            expectations.at_most(("own", [("outa", ("quantity", _q(2, "V")))]))
        with self.assertRaisesRegex(TypeError, "^ratio_outa: not a quantity$"):
            expectations.at_most(("same", ("refused", "not a quantity")))
        with self.assertRaisesRegex(
            ValueError, r"^ratio_\{\}_\{\}: a label of several values' expectations"
        ):
            _expectations.Expectations(
                ratios, "ratio_{}_{}", holds_pb2.HOLDS_UNSPECIFIED, _QuantityError
            )

    def test_a_fraction_that_isnt_a_number_raises_pythons_error(self) -> None:
        """As PyO3 raised it of `within_relative`'s argument, with its
        note, which a report's traceback prints."""
        currents = _each(["3"], [_quantity(1, "A")])
        expectations = _expectations.Expectations(
            currents, "current_code{}", holds_pb2.HOLDS_UNSPECIFIED, _QuantityError
        )
        target = ("same", ("quantity", _q(1, "A")))
        self.assertTrue(
            _recorded_all(expectations.within_relative(target, ("same", 1)))[0].passed
        )
        for fraction, error, words in (
            ("0.1", TypeError, "must be real number, not str"),
            (10**400, OverflowError, "int too large to convert to float"),
        ):
            with self.subTest(error.__name__), self.assertRaises(error) as raised:
                expectations.within_relative(target, ("own", [("3", fraction)]))
            self.assertEqual(str(raised.exception), words)
            self.assertEqual(
                raised.exception.__notes__, ["while processing 'fraction'"]
            )

    def test_a_quantity_is_refused_by_the_callers_error(self) -> None:
        with self.assertRaisesRegex(
            _QuantityError, r"^x: a quantity without its unit$"
        ):
            _expectation(
                ("quantity", quantity_pb2.Quantity(value=1).SerializeToString())
            )
        expectation = _expectation(_quantity(1, "A"))
        with self.assertRaisesRegex(
            _QuantityError, r"^x: a value in A is held to a limit in V, of another"
        ):
            expectation.at_most(_q(1, "V"))
        # Anything else is a ValueError.
        with self.assertRaises(ValueError) as raised:
            _expectation(_quantity(1, "V")).between(_q(1, "mV"), _q(1, "V"))
        self.assertIs(type(raised.exception), ValueError)

    def test_an_empty_range_is_refused_in_spec_pys_words(self) -> None:
        expectation = _expectation(_quantity(1, "V"))
        with self.assertRaisesRegex(ValueError, r"^empty range \[0.5, 0.4\]$"):
            expectation.between(_q(0.5, "V"), _q(0.4, "V"))
        with self.assertRaisesRegex(ValueError, r"^empty range \[nan, 1.0\]$"):
            expectation.between(_q(math.nan, "V"), _q(1, "V"))
        with self.assertRaisesRegex(ValueError, r"^empty range \[1.5, 0.5\]$"):
            expectation.within(_q(1.0, "V"), _q(-0.5, "V"))

    def test_a_bound_is_written_as_pythons_repr(self) -> None:
        """The crate's repr of a float is Python's, held to it on doubles of
        every size, subnormal ones too, and at the edges of its layout."""
        rng = random.Random(1)
        values = [
            0.0,
            -0.0,
            1e-4,
            9.999999999999999e-05,
            1e16,
            9999999999999998.0,
            1e15,
            5e-324,
            sys.float_info.max,
            sys.float_info.min,
            -math.inf,
            0.1 + 0.2,
        ]
        values += [
            struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0]
            for _ in range(2000)
        ]
        values += [
            rng.uniform(-1, 1) * 10.0 ** rng.randint(-20, 20) for _ in range(2000)
        ]
        values += [float(rng.randint(-(10**17), 10**17)) for _ in range(500)]
        expectation = _expectation(_quantity(1, "V"))
        for value in values:
            if math.isnan(value) or value == math.inf:
                continue
            # A range from just above it to it, empty, names it.
            with self.assertRaises(ValueError) as raised:
                expectation.between(_q(math.inf, "V"), _q(value, "V"))
            self.assertEqual(str(raised.exception), f"empty range [inf, {value}]")

    def test_a_drop_is_of_zero_within_ngspices_noise(self) -> None:
        """The crate's noise of a drop is twice tolerances.py's `VNTOL`."""
        noise = 2 * VNTOL
        _expectation(_quantity(-noise, "V"), "drop", holds_pb2.SUPPLY_WIRING)
        with self.assertRaisesRegex(ValueError, rf"the simulator's noise, {noise:g} V"):
            _expectation(
                _quantity(math.nextafter(-noise, -math.inf), "V"),
                "drop",
                holds_pb2.SUPPLY_WIRING,
            )

    def test_a_value_is_a_quantity_or_a_statistic(self) -> None:
        with self.assertRaisesRegex(ValueError, 'not "number"$'):
            _expectation(("number", b""))
        with self.assertRaises(TypeError):
            _expectation(("quantity", "1 V"))


def _estimate(unit: str = "V", spread: bool = False) -> _expectations.Estimate:
    return _expectations.Estimate(
        1.0, 0.8, 1.3, 10, 0.95, spread, False, unit, spread, _QuantityError
    )


class StatisticsExtensionTest(unittest.TestCase):
    """Statistics of Monte Carlo samples and their arithmetic: samples
    cross as `ledare.Quantity`'s bytes, an estimate as the crate's value,
    read field by field; and its errors are spec.py's classes, or of a
    quantity the caller's, which the estimate passes on."""

    def test_an_estimate_is_read_field_by_field(self) -> None:
        estimate = _estimate(spread=True)
        self.assertEqual(
            (estimate.estimate, estimate.lower, estimate.upper, estimate.samples),
            (1.0, 0.8, 1.3, 10),
        )
        self.assertEqual(
            (estimate.confidence, estimate.unit, estimate.spread, estimate.negated),
            (0.95, "V", True, False),
        )
        negated = estimate.scaled(-2.0)
        self.assertEqual((negated.lower, negated.upper), (1.3 * -2.0, 0.8 * -2.0))
        self.assertTrue(negated.negated)
        self.assertFalse(negated.absolute().negated)

    def test_a_quantity_crosses_as_its_bytes(self) -> None:
        shifted = _estimate().minus(_q(100, "mV"))
        self.assertEqual((shifted.unit, shifted.spread), ("V", False))
        divided = _estimate().divided(_q(2, "V"))
        self.assertEqual((divided.unit, divided.estimate), ("", 0.5))
        self.assertEqual(divided.stated("1").unit, "1")
        self.assertEqual(_estimate("").plus_number(1.0).estimate, 2.0)

    def test_its_errors_are_spec_pys_and_the_callers(self) -> None:
        with self.assertRaisesRegex(
            TypeError, "^an estimate in V shifts by a quantity"
        ):
            _estimate().plus_number(1.0)
        with self.assertRaisesRegex(
            ValueError, "^an estimate in dB, a level, takes no"
        ):
            _estimate("dB").scaled(2.0)
        with self.assertRaisesRegex(ZeroDivisionError, "^float division by zero$"):
            _estimate().divided(_q(0, "V"))
        # Of a unit, the caller's error, which an estimate's arithmetic
        # passes on to the estimates that it makes.
        with self.assertRaises(_QuantityError):
            _estimate("").stated("furlong")
        with self.assertRaises(_QuantityError):
            _estimate("").scaled(2.0).stated("furlong")

    def test_samples_cross_as_quantities_bytes(self) -> None:
        samples = [_q(1, "mV"), _q(2, "mV"), _q(0.003, "V")]
        values, unit = _expectations.samples(samples, None, "sigma", _QuantityError)
        self.assertEqual(unit, "V")
        self.assertEqual(len(values), 3)
        spread = _expectations.sigma(samples, "mV", _QuantityError)
        self.assertEqual((spread.unit, spread.samples), ("mV", 3))
        self.assertTrue(spread.spread and spread.difference)
        average = _expectations.mean(samples, "mV", _QuantityError)
        self.assertAlmostEqual(average.estimate, 2.0)
        with self.assertRaisesRegex(_QuantityError, "^sigma: samples in dB establish"):
            _expectations.sigma([_q(1, "dB"), _q(2, "dB")], None, _QuantityError)
        with self.assertRaisesRegex(
            ValueError, r"needs at least two values, got \(1,\)"
        ):
            _expectations.mean(samples[:1], None, _QuantityError)

    def test_the_quantiles_are_of_the_crates_confidence(self) -> None:
        self.assertEqual(_expectations.CONFIDENCE, 0.95)
        self.assertEqual(_expectations.MOST_SAMPLES, 10_000)
        self.assertIsNone(_expectations.quantiles(0))
        high, low, t = _expectations.quantiles(4) or (0.0, 0.0, 0.0)
        self.assertTrue(low < 4 < high)
        self.assertAlmostEqual(t, 2.131847, places=6)


class GradientsExtensionTest(unittest.TestCase):
    """Gradient sensitivities: a measurement's values at the cases cross as
    floats, in the cases' order, and a sensitivity to each parameter comes
    back as its unit and its figures; a sensitivity's figures cross as
    floats, whose worsts it gives; and a unit refused is the caller's
    error."""

    def test_the_values_cross_in_the_cases_order(self) -> None:
        cases = _expectations.gradient_cases()
        self.assertEqual(len(cases), 16)
        # A part of 20 mV per side along the NMOS's x, of either gradient.
        numbers = [
            0.02 * sign if (polarity, axis) == ("nmos", "x") else 0.0
            for _, polarity, axis, sign in cases
        ]
        threshold, current_factor = _expectations.gradient_sensitivity(
            numbers, "V", _QuantityError
        )
        self.assertEqual(threshold, ("V/(V/m)", (0.002, 0.0, 0.0, 0.0)))
        self.assertEqual(current_factor, ("V/(%/mm)", (0.02, 0.0, 0.0, 0.0)))

    def test_the_gradients_are_the_crates(self) -> None:
        self.assertEqual(
            (
                _expectations.THRESHOLD_GRADIENT,
                _expectations.CURRENT_FACTOR_GRADIENT,
                _expectations.PERCENT_PER_MM,
            ),
            (10.0, 10.0, 10.0),
        )
        self.assertEqual(
            (_expectations.THRESHOLD_UNIT, _expectations.CURRENT_FACTOR_UNIT),
            ("V/m", "%/mm"),
        )

    def test_a_sensitivity_gives_its_worsts(self) -> None:
        sensitivity = _expectations.Sensitivity(3.0, -4.0, 0.0, -2.0)
        self.assertEqual(
            (sensitivity.nmos, sensitivity.pmos, sensitivity.worst), (5.0, 2.0, 7.0)
        )
        self.assertEqual(_expectations.hypot([3.0, 4.0, 12.0]), 13.0)
        self.assertEqual(_expectations.hypot([]), 0.0)

    def test_a_unit_refused_is_the_callers_error(self) -> None:
        with self.assertRaises(_QuantityError):
            _expectations.gradient_sensitivity([0.0] * 16, "furlong", _QuantityError)


if __name__ == "__main__":
    unittest.main()
