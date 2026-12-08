# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Measured SKY130 fs/27 C history regression for both StrongARM layouts.

At nominal VDD and CM=0.8 VDD, run [+10, x, x, -10, x, x] mV continuously,
for x=-0.25 and +0.25 mV. The prior 2 ns extraction retained the decisions
[+, +, +, -, -, -]. Each small input must now decide its own sign after
either history, at the target's BUILT clock and load. No clock/size override.

Each run is the decisions' call of the bench's ComparatorCycles
(bench_calls.py) at fs, 27 C and that common mode, its differences and its
transient's step and integration changed, run alone; and again with the
internal roots M1.d and M10.d saved, its `precharged` nets, checking that
saving them leaves the decisions alone.

This guards this measured case, not universal reset or offset qualification.
Keep the full spec's threshold scan, PVT, timing, mismatch and gradient tests.
Internal-root reset levels are diagnostics, not a new precision bound;
there is no assertion about zero-input polarity or sub-mV decision time.
"""

from __future__ import annotations

import math
import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.strongarm import bench_calls
from blocks.strongarm.strongarm_pb2 import StrongArmParameters, StrongArmRequirements
from ledare import block as block_lib
from ledare.circuit import extraction_pb2
from ledare.layout import extracted
from ledare.pdk import stress_estimates
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import data_run, data_spec
from ledare.spec.conditions import Condition
from ledare.spec.measurements.library.comparator_cycles import ComparatorCycles
from ledare.spec.measurements.library.comparator_cycles_pb2 import (
    ComparatorCycle,
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.roles_pb2 import Probe
from third_party.python import sharded_unittest

STRONGARM_FOUR_TRACKS = block_lib.load("//blocks/strongarm:strongarm_four_tracks")
STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator

_ROOTS = ("M1.d", "M10.d")
# Four sessions per test method (two signs, production and capture each),
# bounded individually, before Bazel's 300 s timeout.
_SESSION_TIMEOUT_S = 60


def _runfile(path: str) -> Path:
    """The file at `path` in the runfiles."""
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(path)
    assert located is not None, path
    return Path(located)


def _load(
    variant: str, pdk: Pdk, directory: Path
) -> tuple[extraction_pb2.Extraction, lvs_report_pb2.LvsReport, StrongArmRequirements]:
    """Read production build outputs, with their own merged target values:
    the verified extraction, its LVS report and its requirements."""
    described = {
        "strongarm": STRONGARM,
        "strongarm_four_tracks": STRONGARM_FOUR_TRACKS,
    }
    target = described[variant]
    parameters = target.parameters(pdk.name, StrongArmParameters)
    requirements = target.requirements(pdk.name, StrongArmRequirements)
    prefix = own_path(f"blocks/strongarm/{variant}_{pdk.name}")
    sources = {
        "layout.gds": _runfile(prefix + ".gds"),
        "extraction.binpb": _runfile(prefix + "_extraction.binpb"),
        "lvs.binpb": _runfile(prefix + "_lvs_report.binpb"),
        "parameters.binpb": target.parameters_file(pdk.name),
        "requirements.binpb": target.requirements_file(pdk.name),
    }
    directory.mkdir()
    for name, source in sources.items():
        (directory / name).write_bytes(source.read_bytes())
    lvs = lvs_report_pb2.LvsReport.FromString((directory / "lvs.binpb").read_bytes())
    extracted.from_files(
        strongarm(parameters, pdk),
        directory / "extraction.binpb",
        directory / "layout.gds",
        lvs,
    )
    extraction = extraction_pb2.Extraction.FromString(
        (directory / "extraction.binpb").read_bytes()
    )
    return extraction, lvs, requirements


class HistoryTest(unittest.TestCase):
    def check_case(self, variant: str, steps: int, gear: bool) -> None:
        output = Path(os.environ["TEST_UNDECLARED_OUTPUTS_DIR"]) / self._testMethodName
        output.mkdir(parents=True)
        pdk = pdk_testing.load("sky130A")
        extraction, lvs, required = _load(variant, pdk, output / "inputs")
        described = {
            "strongarm": STRONGARM,
            "strongarm_four_tracks": STRONGARM_FOUR_TRACKS,
        }
        params = described[variant].parameters(pdk.name, StrongArmParameters)
        # Normal policy: SKY130 has native BSIM4 stress, so load() returns no
        # Ledare stress estimate and leaves its extracted SA/SB alone.
        block = bench_calls.under_test(
            params,
            pdk,
            extraction=extraction,
            lvs=lvs,
            stress_estimates=[e.name for e in stress_estimates.load(pdk)],
        )
        condition = Condition(
            pdk, corner="fs", temperature_c=27.0, values=(("common_mode", 0.8, "1"),)
        )
        requests = bench_calls.call(
            data_spec.found_of(bench_calls.SPEC), block, "test_decisions", condition
        )
        method = "gear" if gear else "trapezoidal"
        for small in (-0.25e-3, 0.25e-3):
            with self.subTest(x=small):
                differences = [10e-3, small, small, -10e-3, small, small]
                parameters = data_run.parameters_of(
                    requests, ComparatorCyclesParameters
                )
                del parameters.differences[:]
                parameters.differences.extend(
                    Quantity(value=d, unit="V") for d in differences
                )
                parameters.max_step.CopyFrom(
                    Quantity(
                        value=value_in(required.clock_period, "s") / steps, unit="s"
                    )
                )
                parameters.gear = gear
                cycles = self._cycles(requests, parameters, pdk)
                print(
                    f"{variant} {method} {steps} steps, x={small} V: decisions "
                    f"{[c.decision for c in cycles]}, times "
                    f"{[value_in(c.decision_time, 's') for c in cycles]} s",
                    flush=True,
                )
                # Observe the internals in a separate solve that saves them,
                # checking that saving them did not change the production
                # classifications.
                del parameters.precharged[:]
                parameters.precharged.extend(Probe(name=f"DUT.{net}") for net in _ROOTS)
                captured = self._cycles(requests, parameters, pdk)
                for index in (1, 4):
                    level = value_in(captured[index].precharge_level, "V")
                    self.assertTrue(math.isfinite(level))
                    print(
                        f"{variant} {method} {steps} steps, x={small} V, cycle {index}: "
                        f"the lower reset root, of {', '.join(_ROOTS)}: {level} V",
                        flush=True,
                    )
                sign = 1 if small > 0 else -1
                expected = [1, sign, sign, -1, sign, sign]
                self.assertEqual(
                    [value_in(c.input_difference, "V") for c in cycles], differences
                )
                self.assertEqual([c.decision for c in cycles], expected)
                self.assertEqual([c.decision for c in captured], expected)

    def _cycles(
        self,
        requests: data_run.PlannedCalls,
        parameters: ComparatorCyclesParameters,
        pdk: Pdk,
    ) -> list[ComparatorCycle]:
        """The decisions' call with `parameters`, run alone."""
        found = data_run.measured(
            ComparatorCycles,
            data_run.with_parameters(requests, parameters),
            pdk,
            ComparatorCyclesResult,
            timeout=_SESSION_TIMEOUT_S,
        )
        return list(found.cycles)

    def test_default_trapezoidal_800(self) -> None:
        self.check_case("strongarm", 800, gear=False)

    def test_default_trapezoidal_1600(self) -> None:
        self.check_case("strongarm", 1600, gear=False)

    def test_default_gear_1600(self) -> None:
        self.check_case("strongarm", 1600, gear=True)

    def test_four_tracks_trapezoidal_800(self) -> None:
        self.check_case("strongarm_four_tracks", 800, gear=False)

    def test_four_tracks_trapezoidal_1600(self) -> None:
        self.check_case("strongarm_four_tracks", 1600, gear=False)

    def test_four_tracks_gear_1600(self) -> None:
        self.check_case("strongarm_four_tracks", 1600, gear=True)


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
