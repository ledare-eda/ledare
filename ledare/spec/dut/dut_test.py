# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That what dut.py writes of Ledare's estimates of a mismatch, which the
runner records of those that a check's samples rest on (ledare/spec/runner,
`record_chosen`), are these records: gf180mcuD's estimate of its poly
resistor's mismatch, dealt, declined and overridden, in the words that the
reports and tables print, but the device class and the tests, which the
runner adds; sky130A has none. The records were written down from what the
Python check recorded of the same estimate when it went (Q4 of the
measurements cleanup), and the runner's tests hold its own records of them
(report_tests.rs)."""

from __future__ import annotations

import unittest
from typing import Any

from google.protobuf import descriptor_pb2, message_factory

from ledare.pdk import mismatch_estimates
from ledare.pdk import testing as pdk_testing
from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut

_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def _record(declined: bool = False, own: float = 0.0) -> spec_report_pb2.ChosenMismatch:
    """gf180mcuD's estimate of its poly resistor's mismatch, as dut.py
    writes it."""
    return spec_report_pb2.ChosenMismatch(
        estimate="estimated_resistor_mismatch",
        phrase="resistor mismatch",
        firmness="Ledare's estimate",
        estimated="Ledare's estimated",
        basis="another PDK's figure",
        source="SKY130's res_high_po and res_xhigh_po",
        missing=(
            "GF's model document gives ppolyf_u_1k no local statistical model "
            "(table 1.4.4), and its models draw no mismatch of it"
        ),
        cell="ppolyf_u_1k",
        coefficient_percent_um=3.47,
        declined=declined,
        own_percent_um=own,
    )


class ChosenMismatchTest(unittest.TestCase):
    def test_dut_writes_these_records(self) -> None:
        """Of every estimate that each PDK loads, as dealt, declined and
        overridden."""
        gf180 = pdk_testing.load("gf180mcuD")
        (estimate,) = mismatch_estimates.load(gf180)
        name = estimate.name
        for declined, overrides, expected in [
            (frozenset(), {}, _record()),
            (frozenset({name}), {}, _record(declined=True)),
            (frozenset(), {name: 2.5}, _record(own=2.5)),
        ]:
            with self.subTest(declined=declined, overrides=overrides):
                self.assertEqual(
                    dut.chosen_mismatch(estimate, declined, overrides), expected
                )
        self.assertEqual(mismatch_estimates.load(pdk_testing.load("sky130A")), [])


class RequirementsClassTest(unittest.TestCase):
    def test_imports_from_descriptor_set_when_not_yet_loaded(self) -> None:
        """Resolves a requirements message whose `_pb2` module was not imported
        with the block's generator, using the spec's `FileDescriptorSet`."""
        full_name = "ledare.MatchingReport"
        with self.assertRaisesRegex(ValueError, "is imported with the block's code"):
            dut.requirements_class(full_name)

        descriptor_set = _FILE_SET()
        file_proto = descriptor_set.file.add()
        file_proto.name = "ledare/signoff/matching/matching_report.proto"
        file_proto.package = "ledare"
        file_proto.message_type.add(name="MatchingReport")
        loaded = dut.requirements_class(full_name, descriptor_set.SerializeToString())
        assert loaded.DESCRIPTOR is not None
        self.assertEqual(loaded.DESCRIPTOR.full_name, full_name)
        # Once imported, subsequent lookups succeed without descriptors too.
        self.assertIs(dut.requirements_class(full_name), loaded)

    def test_missing_message_in_descriptor_set_raises(self) -> None:
        empty = _FILE_SET().SerializeToString()
        with self.assertRaisesRegex(ValueError, "is in the block's descriptors"):
            dut.requirements_class("ledare.spec.NoSuchMessage", empty)


if __name__ == "__main__":
    unittest.main()
