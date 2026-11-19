"""The expectation core in Rust, ledare.spec._expectations
(expectations_extension.rs), imported as spec.py imports it: an
expectation's values cross as `ledare.Quantity`'s bytes and a statistic as
`ledare.Statistic`'s, a condition as a bool and what spec.py refused as its
words, several values (`every`, `each`) as the crate's own values, its
limit's bounds as quantities, by key of `each`'s, and the measurement that
it records as `ledare.Measurement`'s bytes; its errors are ValueErrors and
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


if __name__ == "__main__":
    unittest.main()
