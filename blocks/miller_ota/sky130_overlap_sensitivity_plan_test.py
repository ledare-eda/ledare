# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The overlap sensitivity's circuit, of the block's own extraction on
sky130A, derived, and its spec check planned up to its first simulation,
which the test doesn't start: its block under test built of it
(sky130_overlap_sensitivity.py), and its tests' simulations planned,
answered by the types, gathered and compiled by the check's first round,
`:sky130_overlap_sensitivity_sky130A_simulations_plan_0`, whose index names
each member that its simulations are, so that the check's run of the spec of
data is kept in a test without a simulation.

    sky130_overlap_sensitivity_plan_test <rlocations of the round's plan and index>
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
from ledare.sim import index_pb2

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")
miller_ota = MILLER_OTA.generator

# The block's extraction on sky130A, with its LVS report, by their paths in
# the runfiles.
_EXTRACTION = own_path("blocks/miller_ota/miller_ota_sky130A_extraction.binpb")
_LVS = own_path("blocks/miller_ota/miller_ota_sky130A_lvs_report.binpb")

# The first round's index, `compiled_0.binpb`, by its path in the runfiles,
# of the round's files.
_INDEX = ""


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
        index = index_pb2.Compiled.FromString(_runfile(_INDEX).read_bytes())
        members = {(member.set, member.key) for member in index.members}
        # An AC analysis where the amplifier idles and at each end of its
        # output's range, at each of the 225 conditions (45 PVT x 5 passive corners).
        self.assertEqual(len(members), 675)


if __name__ == "__main__":
    # The round's files, each an argument of its own.
    given = [path for path in sys.argv[1:] if path.endswith(".binpb")]
    sys.argv[1:] = [path for path in sys.argv[1:] if not path.endswith(".binpb")]
    (_INDEX,) = [path for path in given if path.endswith("/compiled_0.binpb")]
    unittest.main()
