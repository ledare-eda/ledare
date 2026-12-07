# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of `block_under_test_parity_test.first_difference` and byte-diff
reporting."""

from __future__ import annotations

import unittest

from framework_tests.private import block_under_test_parity_test as parity
from ledare.quantity import quantity_pb2
from ledare.spec.dut import dut_pb2


class FirstDifferenceTest(unittest.TestCase):
    def test_equal_messages_return_none(self) -> None:
        a = dut_pb2.BlockUnderTest(parameters=b"\x01\x02")
        b = dut_pb2.BlockUnderTest(parameters=b"\x01\x02")
        self.assertIsNone(parity.first_difference(a, b))

    def test_reports_scalar_and_presence_path(self) -> None:
        a = dut_pb2.BlockUnderTest(parameters=b"\x01")
        b = dut_pb2.BlockUnderTest(parameters=b"\x02")
        diff = parity.first_difference(a, b)
        assert diff is not None
        self.assertIn("parameters:", diff)

        c = dut_pb2.BlockUnderTest(area=quantity_pb2.Quantity(value=1.0, unit="m^2"))
        d = dut_pb2.BlockUnderTest()
        diff2 = parity.first_difference(c, d)
        assert diff2 is not None
        self.assertIn("area (presence):", diff2)

    def test_distinguishes_negative_zero_float_bits(self) -> None:
        a = dut_pb2.BlockUnderTest(area=quantity_pb2.Quantity(value=0.0, unit="m^2"))
        b = dut_pb2.BlockUnderTest(area=quantity_pb2.Quantity(value=-0.0, unit="m^2"))
        diff = parity.first_difference(a, b)
        assert diff is not None
        self.assertIn("area.value:", diff)

    def test_reports_nested_map_key_and_value_path(self) -> None:
        a = dut_pb2.BlockUnderTest()
        a.coupling["out"].aggressors["clk"].CopyFrom(
            quantity_pb2.Quantity(value=1e-15, unit="F")
        )
        b = dut_pb2.BlockUnderTest()
        b.coupling["out"].aggressors["clk"].CopyFrom(
            quantity_pb2.Quantity(value=2e-15, unit="F")
        )
        diff = parity.first_difference(a, b)
        assert diff is not None
        self.assertIn("coupling['out'].aggressors['clk'].value:", diff)

    def test_reports_repeated_length_and_element_path(self) -> None:
        a = dut_pb2.BlockUnderTest(
            cases=[dut_pb2.BlockCase(name="Determinism", test="determinism")]
        )
        b = dut_pb2.BlockUnderTest(
            cases=[dut_pb2.BlockCase(name="Places", test="places")]
        )
        diff = parity.first_difference(a, b)
        assert diff is not None
        self.assertIn("cases[0].name:", diff)

        c = dut_pb2.BlockUnderTest()
        diff_len = parity.first_difference(a, c)
        assert diff_len is not None
        self.assertIn("cases (len):", diff_len)


if __name__ == "__main__":
    unittest.main()
