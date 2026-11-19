"""The expectation core in Rust, ledare.spec._expectations
(expectations_extension.rs), imported as spec.py and reports.py import it:
an expectation's values cross as `ledare.Quantity`'s bytes and a statistic
as `ledare.Statistic`'s, its limit's bounds as quantities, and the
measurement that it records as `ledare.Measurement`'s bytes; its errors are
ValueErrors in the words that spec.py raised, or of a quantity the caller's
own class; and it is a library of its own, apart from the layout's core and
the quantities' extension. expectations_rust_test tests what the crate
computes, and spec_test the Python API over it."""

import math
import random
import struct
import sys
import unittest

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
    value: tuple[str, bytes],
    label: str = "x",
    holds: int = holds_pb2.HOLDS_UNSPECIFIED,
) -> _expectations.Expectation:
    return _expectations.Expectation(label, False, [("", value)], holds, _QuantityError)


def _recorded(made: _expectations.Made) -> measurement_pb2.Measurement:
    return measurement_pb2.Measurement.FromString(made.record())


class ExpectationsExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_expectations.__file__.endswith("ledare/spec/_expectations.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)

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
        values = [(str(n), _quantity(v, "V")) for n, v in enumerate([1, 3, 2, 3, 0.5])]
        expectation = _expectations.Expectation(
            "swing", True, values, holds_pb2.HOLDS_UNSPECIFIED, _QuantityError
        )
        measured = _recorded(expectation.at_most(_q(4, "V")))
        self.assertEqual(measured.every, measurement_pb2.Every(key="1", count=5))
        self.assertEqual((measured.value, measured.margin), (3.0, 1.0))
        functional = _recorded(
            _expectations.functional("ready", True, [("0", 1.0), ("1", 0.0)])
        )
        self.assertEqual(functional.every.key, "1")
        self.assertFalse(functional.passed)
        self.assertFalse(functional.quantity)

    def test_measurements_cross_as_messages(self) -> None:
        def measurement(margin: float, relative: float | None) -> bytes:
            m = measurement_pb2.Measurement(margin=margin, passed=margin >= 0)
            if relative is None:
                m.no_relative_margin = True
            else:
                m.relative_margin = relative
            return m.SerializeToString()

        relative = [measurement(3.0, 0.1), measurement(1.0, 0.5)]
        self.assertIs(_expectations.by_margin(relative), False)
        self.assertEqual(_expectations.worst(relative), 0)
        self.assertEqual(_expectations.least(relative, True), 1)
        mixed = [measurement(3.0, 0.1), measurement(1.0, None)]
        self.assertIs(_expectations.by_margin(mixed), True)
        self.assertEqual(_expectations.worst(mixed), 1)
        with self.assertRaisesRegex(
            ValueError, r"^min\(\) iterable argument is empty$"
        ):
            _expectations.worst([])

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
            _expectation(("quantity", "1 V"))  # ty: ignore[invalid-argument-type]


if __name__ == "__main__":
    unittest.main()
