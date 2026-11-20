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

from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut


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
        gf180 = pdk_lib.load("gf180mcuD")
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
        self.assertEqual(mismatch_estimates.load(pdk_lib.load("sky130A")), [])


if __name__ == "__main__":
    unittest.main()
