"""Focused extracted-coupling regression for the SKY130 comparator."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_pb2 import (
    DoubleTailParameters,
    DoubleTailRequirements,
)
from ic.blocks.double_tail.double_tail_spec import DoubleTailSpec
from ic.ledare import built
from ic.ledare.layout import extracted, verification_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec import runner, spec_report_pb2

# The double tail's parameters and requirements on sky130A, which BUILD
# passes.
_PARAMETER_FILES = built.parameter_files()
_REQUIREMENT_FILES = built.requirement_files()


def _file(name: str) -> Path:
    path = f"_main/ic/blocks/double_tail/{name}"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


class CouplingTest(unittest.TestCase):
    def test_sky130_extracted_input_coupling(self) -> None:
        pdk = pdk_lib.load("sky130A")
        params = _PARAMETER_FILES.read("sky130A", DoubleTailParameters)
        lvs = verification_pb2.LvsReport.FromString(
            _file("double_tail_sky130A_lvs_report.binarypb").read_bytes()
        )
        dut = extracted.from_files(
            double_tail(params, pdk),
            _file("double_tail_sky130A_extracted.spice"),
            _file("double_tail_sky130A.gds"),
            lvs,
        )
        report = runner.run_spec(
            DoubleTailSpec,
            dut,
            pdk,
            params,
            spec_report_pb2.SpecReport(),
            tests=("test_coupling",),
            requirements=_REQUIREMENT_FILES.read("sky130A", DoubleTailRequirements),
        )
        self.assertFalse(report.errors, report)
        self.assertEqual(
            {m.label for m in report.measurements}, {"inp_coupling", "inn_coupling"}
        )
        for measurement in report.measurements:
            with self.subTest(net=measurement.label):
                self.assertGreater(measurement.value, 0)
                self.assertTrue(measurement.passed, measurement)


if __name__ == "__main__":
    unittest.main()
