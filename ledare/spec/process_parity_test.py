# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests for `ledare.spec.process_parity`."""

from __future__ import annotations

import unittest
from types import ModuleType

from ledare.quantity import quantity, quantity_pb2
from ledare.spec import process_parity, process_pb2


def _module(
    *,
    threshold: dict[str, float] | None = None,
    current_factor: dict[str, float] | None = None,
) -> ModuleType:
    mod = ModuleType("fixture_process")
    if threshold is not None:
        setattr(mod, "THRESHOLD_GRADIENT_V_PER_M", threshold)
    if current_factor is not None:
        setattr(mod, "CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM", current_factor)
    return mod


def _gradients(
    entries: dict[str, tuple[tuple[float, str] | None, tuple[float, str] | None]],
) -> process_pb2.ProcessGradients:
    msg = process_pb2.ProcessGradients()
    for pdk, (threshold, current_factor) in entries.items():
        entry = msg.pdks[pdk]
        if threshold is not None:
            entry.threshold_gradient.CopyFrom(
                quantity_pb2.Quantity(value=threshold[0], unit=threshold[1])
            )
        if current_factor is not None:
            entry.current_factor_gradient.CopyFrom(
                quantity_pb2.Quantity(value=current_factor[0], unit=current_factor[1])
            )
    return msg


class ProcessParityTest(unittest.TestCase):
    def test_matching_quantities_and_equivalent_units_pass(self) -> None:
        msg = _gradients(
            {
                "pdk_a": ((10.0, "V/m"), (1.0, "%/mm")),
                "pdk_b": ((10.0, "mV/mm"), (10.0, "%/cm")),
            }
        )
        mod = _module(
            threshold={"pdk_a": 10.0, "pdk_b": 10.0},
            current_factor={"pdk_a": 1.0, "pdk_b": 1.0},
        )
        process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_partial_fixture_matches_when_both_omit_constant(self) -> None:
        msg = _gradients({"pdk_a": ((10.0, "V/m"), None)})
        mod = _module(threshold={"pdk_a": 10.0})
        process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_refuses_value_drift(self) -> None:
        msg = _gradients({"pdk_a": ((12.0, "V/m"), (1.0, "%/mm"))})
        mod = _module(threshold={"pdk_a": 10.0}, current_factor={"pdk_a": 1.0})
        with self.assertRaisesRegex(AssertionError, r"pdk_a\.threshold_gradient"):
            process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_refuses_missing_and_extra_pdks(self) -> None:
        msg = _gradients({"pdk_a": ((10.0, "V/m"), (1.0, "%/mm"))})
        mod = _module(
            threshold={"pdk_a": 10.0, "pdk_b": 10.0},
            current_factor={"pdk_a": 1.0, "pdk_b": 1.0},
        )
        with self.assertRaisesRegex(AssertionError, r"PDK keys"):
            process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_refuses_unset_field_when_module_defines_it(self) -> None:
        msg = _gradients({"pdk_a": ((10.0, "V/m"), None)})
        mod = _module(threshold={"pdk_a": 10.0}, current_factor={"pdk_a": 1.0})
        with self.assertRaisesRegex(
            AssertionError, r"current_factor_gradient is unset"
        ):
            process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_refuses_extra_field_when_module_omits_it(self) -> None:
        msg = _gradients({"pdk_a": ((10.0, "V/m"), (1.0, "%/mm"))})
        mod = _module(threshold={"pdk_a": 10.0})
        with self.assertRaisesRegex(AssertionError, r"current_factor_gradient is set"):
            process_parity.assert_matches_module(msg, mod, source="fixture.binpb")

    def test_refuses_wrong_dimension(self) -> None:
        msg = _gradients({"pdk_a": ((10.0, "V"), (1.0, "%/mm"))})
        mod = _module(threshold={"pdk_a": 10.0}, current_factor={"pdk_a": 1.0})
        with self.assertRaises(quantity.QuantityError):
            process_parity.assert_matches_module(msg, mod, source="fixture.binpb")


if __name__ == "__main__":
    unittest.main()
