# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The overlap sensitivity's circuit, of the block's own extraction on
sky130A, checked against its spec of data and run through the runner as the
script runs it, up to its first simulation, which it doesn't start: the
circuit derived, its block under test built, and its tests' requests
planned, answered by the types and gathered, so that the script's run of
the spec of data is kept in a test without a simulation."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from python.runfiles import runfiles

from blocks.miller_ota import sky130_overlap_sensitivity as tool
from blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters, MillerOtaRequirements
from blocks.miller_ota.sky130_passive_sweep import passive_corner
from ledare import block as block_lib
from ledare.layout import extracted
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import data_run, data_spec, stages

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")
miller_ota = MILLER_OTA.generator

# The block's spec of data and its extraction on sky130A, with its LVS
# report, by their paths in the runfiles.
_SPEC = own_path("blocks/miller_ota/miller_ota_verification_data_spec.binpb")
_EXTRACTED = own_path("blocks/miller_ota/miller_ota_sky130A_extracted.spice")
_LVS = own_path("blocks/miller_ota/miller_ota_sky130A_lvs_report.binpb")


class _Planned(Exception):
    """Raised where the run would start simulating its first stage, after
    planning and merging it: in the loop of a pool's stages that the run
    plans through (ledare/spec/stages.py)."""


def _runfile(path: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    located = found.Rlocation(path)
    assert located is not None, path
    return Path(located)


class OverlapPlanTest(unittest.TestCase):
    def test_the_sensitivity_circuit_plans_its_tests_requests(self) -> None:
        pdk = pdk_lib.load("sky130A")
        params = MILLER_OTA.parameters(pdk.name, MillerOtaParameters)
        schematic = miller_ota(params, pdk)
        lvs = lvs_report_pb2.LvsReport.FromString(_runfile(_LVS).read_bytes())
        original = extracted.block(
            schematic, _runfile(_EXTRACTED).read_text(), lvs, pdk
        )
        dut, _, removed, capacitance = tool.derived(original, pdk, params.cc_multiplier)
        self.assertTrue(removed)
        self.assertGreater(capacitance, 0.0)
        selected = passive_corner(pdk, "ll")
        block = tool.under_test(
            params,
            MILLER_OTA.requirements(pdk.name, MillerOtaRequirements),
            schematic,
            dut,
            selected,
        )
        found = data_spec.found_of(_SPEC)
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(stages, "_simulated", side_effect=_Planned),
        ):
            with self.assertRaises(_Planned):
                data_run.run(
                    found,
                    data_run.measurement_types(found),
                    block,
                    selected,
                    list(tool.TESTS),
                    Path(directory),
                )
            requests = list((Path(directory) / "stage_0_plan_requests").iterdir())
        # An AC analysis where the amplifier idles and at each end of its
        # output's range, at each of the 45 conditions.
        self.assertEqual(len(requests), 135)


if __name__ == "__main__":
    unittest.main()
