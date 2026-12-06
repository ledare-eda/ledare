# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The overlap sensitivity's circuit, of the block's own extraction on
sky130A, derived, and its spec check planned up to its first simulation,
which the test doesn't start: its block under test built of it
(sky130_overlap_sensitivity.py), and its tests' requests planned, answered
by the types, gathered and merged by the check's first round,
`:sky130_overlap_sensitivity_sky130A_simulations_plan_0`, whose merged plan
names each request, so that the check's run of the spec of data is kept in
a test without a simulation.

    sky130_overlap_sensitivity_plan_test <rlocation of the round's merged plan>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.miller_ota import sky130_overlap_sensitivity as tool
from blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ledare import block as block_lib
from ledare.circuit import extraction_pb2
from ledare.layout import extracted
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import preparation_pb2

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")
miller_ota = MILLER_OTA.generator

# The block's extraction on sky130A, with its LVS report, by their paths in
# the runfiles.
_EXTRACTION = own_path("blocks/miller_ota/miller_ota_sky130A_extraction.binpb")
_LVS = own_path("blocks/miller_ota/miller_ota_sky130A_lvs_report.binpb")

# The first round's merged plan, by its path in the runfiles.
_PLAN = ""


def _runfile(path: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    located = found.Rlocation(path)
    assert located is not None, path
    return Path(located)


class OverlapPlanTest(unittest.TestCase):
    def test_the_sensitivity_circuit_is_derived(self) -> None:
        pdk = pdk_testing.load("sky130A")
        params = MILLER_OTA.parameters(pdk.name, MillerOtaParameters)
        schematic = miller_ota(params, pdk)
        lvs = lvs_report_pb2.LvsReport.FromString(_runfile(_LVS).read_bytes())
        extraction = extraction_pb2.Extraction.FromString(
            _runfile(_EXTRACTION).read_bytes()
        )
        original = extracted.of_extraction(schematic, extraction, lvs).block
        _, removed, capacitance = tool.derived(original, params.cc_multiplier)
        self.assertTrue(removed)
        self.assertGreater(capacitance, 0.0)

    def test_the_sensitivity_circuit_plans_its_tests_requests(self) -> None:
        plan = preparation_pb2.Preparation.FromString(_runfile(_PLAN).read_bytes())
        requests = {
            session.digest
            for invocation in plan.invocations
            for session in invocation.sessions
        }
        # An AC analysis where the amplifier idles and at each end of its
        # output's range, at each of the 225 conditions (45 PVT x 5 passive corners).
        self.assertEqual(len(requests), 675)


if __name__ == "__main__":
    _PLAN = sys.argv.pop(1)
    unittest.main()
