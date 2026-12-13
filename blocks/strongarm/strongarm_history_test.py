# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Measured SKY130 fs/27 C history regression for both StrongARM layouts.

Guards the opposite-history window rather than the static offset, which the
spec's `test_systematic_offset` holds to ±max_systematic_offset (±1.5 mV) over
the full PVT grid. At nominal VDD and CM=0.8 VDD, each shard first locates the
layout's static offset `V_off` with its own integration settings — the midpoint
of the coarsely bisected `[+10 mV, x]` and `[-10 mV, x]` decision thresholds —
and checks `|V_off| <= max_systematic_offset`. It then runs
`[+10 mV, V_off + x, V_off + x, -10 mV, V_off + x, V_off + x]` continuously for
`x = -0.25` and `+0.25 mV`, requiring each small input to decide `sign(x)` at
the target's BUILT clock and load (no clock/size override).

A fixed probe around 0 V at ±0.25 mV is rejected: the three-level layout's
built-in crossing asymmetry already puts its static offset around +244..+245 uV
here, leaving only 2.6..4.3 uV of margin to +0.25 mV; the frame-fill step 14
spacing change moved that offset by +6.8 uV without widening the 4.4 uV history
window (against 1,238 uV at the prior 2 ns clock). Centring on `V_off` decouples
the reset-history check from benign microvolt static-offset drift while still
rejecting the 2 ns incomplete-reset failure (1,238 uV on three levels, 1,328 uV
on four tracks) on both signs and both layouts.

Each run is the decisions' call of the bench's ComparatorCycles
(bench_calls.py) at fs, 27 C and that common mode, its differences and its
transient's step and integration changed, run alone; and again reading the
internal roots, M1's and M10's drains, its `precharged` probes, each the mean
of its fingers' drains of the extracted layout, whose places the block's cells
give (proposals/done/names_and_terminals.md, step 5), checking that reading them
leaves the decisions alone.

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

# The internal roots, the input pair's drains, each read at its fingers.
_ROOTS = ("M1.d", "M10.d")
_HISTORY_INPUT_V = 10e-3
_PROBE_OFFSET_V = 0.25e-3
# Coarse threshold bracket width for locating V_off = 0.5 * (V_th(+10 mV) +
# V_th(-10 mV)). <= 50 uV bounds the midpoint error to +-25 uV (a tenth of the
# +-0.25 mV probe) in 7 iterations per threshold from +-2 * max_systematic_offset.
_BISECT_TOLERANCE_V = 50e-6
# Each ngspice session is bounded individually, well before Bazel's 300 s
# shard timeout.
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
) -> tuple[
    extraction_pb2.Extraction, lvs_report_pb2.LvsReport, StrongArmRequirements, Path
]:
    """Read production build outputs, with their own merged target values:
    the verified extraction, its LVS report, its requirements and the path
    of its cells, which give its fingers' places."""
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
        "cells.binpb": _runfile(prefix + "_cells.binpb"),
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
    return extraction, lvs, requirements, directory / "cells.binpb"


class HistoryTest(unittest.TestCase):
    def check_case(self, variant: str, steps: int, gear: bool) -> None:
        output = Path(os.environ["TEST_UNDECLARED_OUTPUTS_DIR"]) / self._testMethodName
        output.mkdir(parents=True)
        pdk = pdk_testing.load("sky130A")
        extraction, lvs, required, cells = _load(variant, pdk, output / "inputs")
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
            cells=cells,
            stress_estimates=[e.name for e in stress_estimates.load(pdk)],
        )
        condition = Condition(
            pdk, corner="fs", temperature_c=27.0, values=(("common_mode", 0.8, "1"),)
        )
        requests = bench_calls.call(
            data_spec.found_of(bench_calls.SPEC), block, "test_decisions", condition
        )
        self._check_history(
            requests, required, pdk, variant=variant, steps=steps, gear=gear
        )

    def _check_history(
        self,
        requests: data_run.PlannedCalls,
        required: StrongArmRequirements,
        pdk: Pdk,
        *,
        variant: str,
        steps: int,
        gear: bool,
    ) -> None:
        method = "gear" if gear else "trapezoidal"
        max_offset = value_in(required.max_systematic_offset, "V")
        bound = 2.0 * max_offset
        pos_lo, pos_hi = self._bisect_threshold(
            requests,
            required,
            pdk,
            history_v=_HISTORY_INPUT_V,
            bound_v=bound,
            steps=steps,
            gear=gear,
        )
        neg_lo, neg_hi = self._bisect_threshold(
            requests,
            required,
            pdk,
            history_v=-_HISTORY_INPUT_V,
            bound_v=bound,
            steps=steps,
            gear=gear,
        )
        v_pos = 0.5 * (pos_lo + pos_hi)
        v_neg = 0.5 * (neg_lo + neg_hi)
        v_off = 0.5 * (v_pos + v_neg)
        print(
            f"{variant} {method} {steps} steps: "
            f"Vth(+10 mV)={v_pos * 1e6:+.2f} uV [{pos_lo * 1e6:+.2f}, {pos_hi * 1e6:+.2f}], "
            f"Vth(-10 mV)={v_neg * 1e6:+.2f} uV [{neg_lo * 1e6:+.2f}, {neg_hi * 1e6:+.2f}], "
            f"V_off={v_off * 1e6:+.2f} uV, window={(v_neg - v_pos) * 1e6:+.2f} uV",
            flush=True,
        )
        self.assertLessEqual(
            abs(v_off),
            max_offset,
            f"{variant} {method} {steps} steps: static offset {v_off * 1e6:+.2f} uV "
            f"exceeds max_systematic_offset {max_offset * 1e6:.0f} uV",
        )
        for small in (-_PROBE_OFFSET_V, _PROBE_OFFSET_V):
            with self.subTest(x=small):
                probed = v_off + small
                differences = [
                    _HISTORY_INPUT_V,
                    probed,
                    probed,
                    -_HISTORY_INPUT_V,
                    probed,
                    probed,
                ]
                parameters = self._parameters(
                    requests, required, differences, steps=steps, gear=gear
                )
                cycles = self._cycles(requests, parameters, pdk)
                print(
                    f"{variant} {method} {steps} steps, V_off={v_off * 1e6:+.2f} uV, "
                    f"x={small * 1e3:+.2f} mV (Vin={probed * 1e6:+.2f} uV): decisions "
                    f"{[c.decision for c in cycles]}, times "
                    f"{[value_in(c.decision_time, 's') for c in cycles]} s",
                    flush=True,
                )
                # Observe the internals in a separate solve that reads them,
                # checking that reading them did not change the production
                # classifications.
                del parameters.precharged[:]
                parameters.precharged.extend(Probe(name=f"DUT/{net}") for net in _ROOTS)
                captured = self._cycles(requests, parameters, pdk)
                for index in (1, 4):
                    level = value_in(captured[index].precharge_level, "V")
                    self.assertTrue(math.isfinite(level))
                    print(
                        f"{variant} {method} {steps} steps, x={small * 1e3:+.2f} mV, "
                        f"cycle {index}: the lower reset root, of {', '.join(_ROOTS)}: "
                        f"{level} V",
                        flush=True,
                    )
                sign = 1 if small > 0 else -1
                expected = [1, sign, sign, -1, sign, sign]
                self.assertEqual(
                    [value_in(c.input_difference, "V") for c in cycles], differences
                )
                self.assertEqual([c.decision for c in cycles], expected)
                self.assertEqual([c.decision for c in captured], expected)

    def _parameters(
        self,
        requests: data_run.PlannedCalls,
        required: StrongArmRequirements,
        differences: list[float],
        *,
        steps: int,
        gear: bool,
    ) -> ComparatorCyclesParameters:
        """Build ComparatorCyclesParameters for `differences` at `steps`/`gear`."""
        parameters = data_run.parameters_of(requests, ComparatorCyclesParameters)
        del parameters.differences[:]
        parameters.differences.extend(Quantity(value=d, unit="V") for d in differences)
        parameters.max_step.CopyFrom(
            Quantity(value=value_in(required.clock_period, "s") / steps, unit="s")
        )
        parameters.gear = gear
        return parameters

    def _decision_after(
        self,
        requests: data_run.PlannedCalls,
        required: StrongArmRequirements,
        pdk: Pdk,
        *,
        history_v: float,
        input_v: float,
        steps: int,
        gear: bool,
    ) -> int:
        """Decision on `input_v` directly after a `history_v` cycle."""
        parameters = self._parameters(
            requests, required, [history_v, input_v], steps=steps, gear=gear
        )
        return self._cycles(requests, parameters, pdk)[1].decision

    def _bisect_threshold(
        self,
        requests: data_run.PlannedCalls,
        required: StrongArmRequirements,
        pdk: Pdk,
        *,
        history_v: float,
        bound_v: float,
        steps: int,
        gear: bool,
    ) -> tuple[float, float]:
        """Coarsely bracket the switching threshold after `history_v` within
        `[-bound_v, +bound_v]` down to `_BISECT_TOLERANCE_V`."""
        lo = -bound_v
        hi = bound_v
        lo_decision = self._decision_after(
            requests,
            required,
            pdk,
            history_v=history_v,
            input_v=lo,
            steps=steps,
            gear=gear,
        )
        hi_decision = self._decision_after(
            requests,
            required,
            pdk,
            history_v=history_v,
            input_v=hi,
            steps=steps,
            gear=gear,
        )
        self.assertEqual(
            lo_decision,
            -1,
            f"after {history_v * 1e3:+.0f} mV, lower bracket {lo * 1e3:+.2f} mV "
            f"decided {lo_decision} instead of -1",
        )
        self.assertEqual(
            hi_decision,
            1,
            f"after {history_v * 1e3:+.0f} mV, upper bracket {hi * 1e3:+.2f} mV "
            f"decided {hi_decision} instead of +1",
        )
        while hi - lo > _BISECT_TOLERANCE_V:
            mid = 0.5 * (lo + hi)
            decision = self._decision_after(
                requests,
                required,
                pdk,
                history_v=history_v,
                input_v=mid,
                steps=steps,
                gear=gear,
            )
            if decision == -1:
                lo = mid
            elif decision == 1:
                hi = mid
            else:
                # Undecided at `mid`: try shrinking from each side and stop if
                # the undecided band itself spans the remaining interval.
                lo_probe = 0.5 * (lo + mid)
                hi_probe = 0.5 * (mid + hi)
                narrowed = False
                if (
                    self._decision_after(
                        requests,
                        required,
                        pdk,
                        history_v=history_v,
                        input_v=lo_probe,
                        steps=steps,
                        gear=gear,
                    )
                    == -1
                ):
                    lo = lo_probe
                    narrowed = True
                if (
                    self._decision_after(
                        requests,
                        required,
                        pdk,
                        history_v=history_v,
                        input_v=hi_probe,
                        steps=steps,
                        gear=gear,
                    )
                    == 1
                ):
                    hi = hi_probe
                    narrowed = True
                if not narrowed:
                    break
        return lo, hi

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
