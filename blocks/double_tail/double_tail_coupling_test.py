# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Focused extracted-coupling regression for the SKY130 comparator: the
spec of data's coupling test, run in process (ledare/spec/data_run.py) on
the block extracted from the layout that the build drew, as its check runs
it after layout."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail import bench_calls
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.layout import extracted
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.signoff import reports_pb2
from ledare.spec import data_run, data_spec

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
double_tail = DOUBLE_TAIL.generator


def _file(name: str) -> Path:
    path = own_path(f"blocks/double_tail/{name}")
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


class CouplingTest(unittest.TestCase):
    def test_sky130_extracted_input_coupling(self) -> None:
        pdk = pdk_lib.load("sky130A")
        params = DOUBLE_TAIL.parameters("sky130A", DoubleTailParameters)
        lvs = reports_pb2.LvsReport.FromString(
            _file("double_tail_sky130A_lvs_report.binpb").read_bytes()
        )
        dut = extracted.from_files(
            double_tail(params, pdk),
            _file("double_tail_sky130A_extracted.spice"),
            _file("double_tail_sky130A.gds"),
            lvs,
            pdk,
        )
        found = data_spec.found_of(bench_calls.SPEC)
        with tempfile.TemporaryDirectory() as directory:
            report = data_run.run(
                found,
                data_run.measurement_types(found),
                bench_calls.under_test(params, pdk, dut, lvs=lvs, coupling=True),
                pdk,
                ["test_coupling"],
                Path(directory),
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
