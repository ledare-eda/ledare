"""The expectation core in Rust, ledare.spec._expectations
(expectations_extension.rs), imported as spec.py and reports.py import it:
limits cross as `ledare.Limit`'s bytes both ways, measurements as
`ledare.Measurement`'s, values as floats and a statistic's bounds as a pair
of them; its errors are ValueErrors in the words that spec.py raised; and
it is a library of its own, apart from the layout's core and the
quantities' extension. expectations_rust_test tests what the crate
computes, and spec_test the Python API over it."""

import math
import random
import struct
import sys
import unittest

from ledare.spec import _expectations, measurement_pb2


def _limit(made: bytes) -> measurement_pb2.Limit:
    return measurement_pb2.Limit.FromString(made)


class ExpectationsExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_expectations.__file__.endswith("ledare/spec/_expectations.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)

    def test_limits_cross_as_messages(self) -> None:
        self.assertEqual(
            _limit(_expectations.at_least(0.0)), measurement_pb2.Limit(at_least=0.0)
        )
        self.assertEqual(
            _limit(_expectations.at_least(0.0)).WhichOneof("kind"), "at_least"
        )
        self.assertEqual(
            _limit(_expectations.at_most(2.5)), measurement_pb2.Limit(at_most=2.5)
        )
        self.assertEqual(
            _limit(_expectations.within(1.0, 0.25)),
            measurement_pb2.Limit(between=measurement_pb2.Range(low=0.75, high=1.25)),
        )
        self.assertEqual(
            _limit(_expectations.within_relative(-2.0, 0.1)).between.low,
            -2.0 - abs(-2.0) * 0.1,
        )
        # A bound of -0 keeps its sign, as Python's message kept it.
        made = _limit(_expectations.between(-0.0, 1))
        self.assertEqual(math.copysign(1.0, made.between.low), -1.0)
        # An int is a bound as its float is.
        self.assertEqual(_limit(_expectations.at_least(1)).at_least, 1.0)

    def test_the_one_nearest_failing_is_measured(self) -> None:
        limit = measurement_pb2.Limit(at_most=4.0).SerializeToString()
        self.assertEqual(
            _expectations.measure(limit, [1.0, 3.0, 2.0, 3.0, 0.5]),
            (1, 3.0, 1.0, 0.25, True),
        )
        # A statistic by the bound that its limit checks, a value that isn't
        # a number before any.
        self.assertEqual(
            _expectations.measure(limit, [(0.8, 1.3), (0.9, 4.5)])[:2], (1, 4.5)
        )
        index, value, margin, relative, passed = _expectations.measure(
            limit, [1.0, math.nan]
        )
        self.assertEqual(index, 1)
        self.assertTrue(math.isnan(value) and math.isnan(margin))
        self.assertTrue(math.isnan(relative))
        self.assertIs(passed, False)
        with self.assertRaisesRegex(ValueError, "^no figures to measure$"):
            _expectations.measure(limit, [])
        with self.assertRaisesRegex(ValueError, "^a limit doesn't decode"):
            _expectations.measure(b"\xff", [1.0])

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

    def test_an_empty_range_is_refused_in_spec_pys_words(self) -> None:
        with self.assertRaisesRegex(ValueError, r"^empty range \[0.5, 0.4\]$"):
            _expectations.between(0.5, 0.4)
        with self.assertRaisesRegex(ValueError, r"^empty range \[nan, 1.0\]$"):
            _expectations.between(math.nan, 1)
        with self.assertRaisesRegex(ValueError, r"^empty range \[1.5, 0.5\]$"):
            _expectations.within(1.0, -0.5)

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
        for value in values:
            if math.isnan(value) or value == math.inf:
                continue
            # A range from just above it to it, empty, names it.
            with self.assertRaises(ValueError) as raised:
                _expectations.between(math.inf, value)
            self.assertEqual(str(raised.exception), f"empty range [inf, {value}]")

    def test_a_value_is_a_float_or_a_pair(self) -> None:
        limit = measurement_pb2.Limit(at_least=0.0).SerializeToString()
        with self.assertRaises(TypeError):
            _expectations.measure(limit, ["1"])
        with self.assertRaisesRegex(ValueError, "expected tuple of length 2"):
            _expectations.measure(limit, [(1.0,)])


if __name__ == "__main__":
    unittest.main()
