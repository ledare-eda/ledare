"""That what dut.py writes of Ledare's estimates of a mismatch, which the
runner of benches and specs as data records of those that a check's samples
rest on, is what runner.py's `record_chosen` records of them: the same
words, coefficient and choices, but the device class and the tests, which
the runner adds from the PDK's descriptor and its plan."""

from __future__ import annotations

import unittest
from types import SimpleNamespace
from typing import cast

from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.spec import preparation_pb2, runner, spec_report_pb2
from ledare.spec import spec as spec_lib
from ledare.spec.dut import dut


class ChosenMismatchTest(unittest.TestCase):
    def test_dut_writes_record_chosen_s_records(self) -> None:
        """Of every estimate that each PDK loads, as dealt, declined and
        overridden."""
        loaded = [pdk_lib.load(name) for name in ("gf180mcuD", "sky130A")]
        self.assertTrue(any(mismatch_estimates.load(pdk) for pdk in loaded))
        for pdk in loaded:
            with self.subTest(pdk=pdk.name):
                self.check(pdk)

    def check(self, pdk: pdk_lib.Pdk) -> None:
        estimated = mismatch_estimates.load(pdk)
        names = [estimate.name for estimate in estimated]
        plan = preparation_pb2.Preparation()
        plan.invocations.add(id="test_a/0/0").sessions.add(estimates=names)
        spec = cast(spec_lib.Spec, SimpleNamespace(pdk=pdk))
        for declined, overrides in [
            (frozenset(), {}),
            (frozenset(names), {}),
            (frozenset(), {name: 2.5 for name in names}),
        ]:
            report = spec_report_pb2.SpecReport(pdk=pdk.name)
            runner.record_chosen(spec, report, plan, estimated, declined, overrides)
            self.assertEqual(len(report.chosen), len(estimated))
            for estimate, chosen in zip(
                sorted(estimated, key=lambda estimate: estimate.name), report.chosen
            ):
                written = dut.chosen_mismatch(estimate, declined, overrides)
                written.device_class = chosen.device_class
                written.tests.extend(chosen.tests)
                self.assertEqual(written, chosen)


if __name__ == "__main__":
    unittest.main()
